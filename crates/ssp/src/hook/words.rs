//! Splits shell text into simple commands, far enough for the guard hook.

/// One simple command: its words with quotes removed, and the files it redirects to or from.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Command {
    pub words: Vec<String>,
    pub redirects: Vec<String>,
}

const MAX_DEPTH: usize = 16;

/// Every command in the text, including those in `$(...)`, backticks and subshells. Returns
/// nothing for text the shell would not run, such as an open quote, or nested too deeply.
pub fn split(script: &str) -> Option<Vec<Command>> {
    let mut parser = Parser { text: script.chars().collect(), at: 0, found: Vec::new() };
    parser.list(None, 0)?;

    Some(parser.found)
}

struct Parser {
    text: Vec<char>,
    at: usize,
    found: Vec<Command>,
}

/// The command being read.
#[derive(Default)]
struct Current {
    command: Command,
    word: Option<String>,
    /// The next word is the target of a redirect.
    redirect: bool,
    /// The next word ends a here-document; `true` means tabs before it are dropped.
    heredoc: Option<bool>,
    pending: Vec<(String, bool)>,
    /// Inside `[[ ... ]]`, where `(`, `|`, `<` and the like are not the shell's operators.
    test: bool,
}

impl Current {
    fn push(&mut self, c: char) {
        self.word.get_or_insert_default().push(c);
    }

    fn end_word(&mut self) {
        let Some(word) = self.word.take() else { return };
        if let Some(tabs) = self.heredoc.take() {
            self.pending.push((word, tabs));
        } else if std::mem::take(&mut self.redirect) {
            self.command.redirects.push(word);
        } else {
            let keyword = |word: &String| ["if", "while", "until", "elif", "!"].contains(&&**word);
            if word == "[[" && self.command.words.iter().all(keyword) {
                self.test = true;
            } else if word == "]]" {
                self.test = false;
            }
            self.command.words.push(word);
        }
    }

    fn end_command(&mut self, found: &mut Vec<Command>) {
        self.end_word();
        self.test = false;
        let command = std::mem::take(&mut self.command);
        if command != Command::default() {
            found.push(command);
        }
    }
}

impl Parser {
    fn next(&mut self) -> Option<char> {
        let c = self.text.get(self.at).copied();
        self.at += usize::from(c.is_some());
        c
    }

    fn peek(&self) -> Option<char> {
        self.text.get(self.at).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        self.at += usize::from(found);
        found
    }

    /// Reads commands until `end`, or to the end of the text when `end` is none.
    fn list(&mut self, end: Option<char>, depth: usize) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }

        let mut current = Current::default();
        while let Some(c) = self.next() {
            if current.test && "()|&;<>\n".contains(c) {
                current.end_word();
                // Still inside, unless that word was `]]`.
                if current.test {
                    continue;
                }
            }
            match c {
                ' ' | '\t' | '\r' => current.end_word(),
                '\n' => {
                    current.end_command(&mut self.found);
                    self.skip_heredocs(&mut current);
                }
                '#' if current.word.is_none() => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.at += 1;
                    }
                }
                '&' if self.peek() == Some('>') => current.end_word(),
                ';' | '&' | '|' => current.end_command(&mut self.found),
                // The list of `name=(...)` is data.
                '(' if current.word.as_deref().is_some_and(starts_array) => self.array(depth)?,
                '(' => {
                    current.end_command(&mut self.found);
                    self.list(Some(')'), depth + 1)?;
                }
                ')' if end == Some(')') => {
                    current.end_command(&mut self.found);
                    return Some(());
                }
                // The end of a `case` pattern: what came before is not a command.
                ')' => current = Current { pending: current.pending, ..Current::default() },
                '<' | '>' => self.redirect(c, &mut current, depth)?,
                '\'' => self.single(current.word.get_or_insert_default())?,
                '"' => self.double(&mut current, depth)?,
                '`' => self.backticks(depth)?,
                '$' => self.dollar(&mut current, depth)?,
                '\\' => match self.next() {
                    Some('\n') | None => {}
                    Some(escaped) => current.push(escaped),
                },
                _ => current.push(c),
            }
        }
        current.end_command(&mut self.found);

        end.is_none().then_some(())
    }

    /// Passes over the words of an array. Only substitutions in it run commands.
    fn array(&mut self, depth: usize) -> Option<()> {
        let mut element = Current::default();
        loop {
            match self.next()? {
                ')' => return Some(()),
                '(' => self.list(Some(')'), depth + 1)?,
                '\'' => self.single(element.word.get_or_insert_default())?,
                '"' => self.double(&mut element, depth)?,
                '`' => self.backticks(depth)?,
                '$' => self.dollar(&mut element, depth)?,
                '\\' => {
                    self.next()?;
                }
                '#' if element.word.is_none() => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.at += 1;
                    }
                }
                ' ' | '\t' | '\r' | '\n' => element.word = None,
                c => element.push(c),
            }
        }
    }

    fn redirect(&mut self, c: char, current: &mut Current, depth: usize) -> Option<()> {
        // In `2>file` the number belongs to the redirect.
        if current.word.as_ref().is_some_and(|word| word.bytes().all(|b| b.is_ascii_digit())) {
            current.word = None;
        }
        current.end_word();

        if self.eat('(') {
            return self.list(Some(')'), depth + 1);
        }
        if c == '<' && self.eat('<') {
            if self.eat('<') {
                // A here-string is text for the command, not a file.
                current.heredoc = None;
                current.redirect = false;
                while self.eat(' ') {}
                let mut ignored = Current::default();
                while let Some(c) = self.peek().filter(|c| !" \t\n;&|<>()".contains(*c)) {
                    self.at += 1;
                    match c {
                        '\'' => self.single(ignored.word.get_or_insert_default())?,
                        '"' => self.double(&mut ignored, depth)?,
                        '$' => self.dollar(&mut ignored, depth)?,
                        _ => {}
                    }
                }
            } else {
                current.heredoc = Some(self.eat('-'));
            }
            return Some(());
        }
        let _ = self.eat('>') || self.eat('&') || self.eat('|');
        current.redirect = true;

        Some(())
    }

    /// Here-document bodies are data, so they are passed over.
    fn skip_heredocs(&mut self, current: &mut Current) {
        for (delimiter, tabs) in std::mem::take(&mut current.pending) {
            loop {
                let mut line = String::new();
                while let Some(c) = self.next().filter(|&c| c != '\n') {
                    line.push(c);
                }
                let line = if tabs { line.trim_start_matches('\t') } else { &line };
                if line == delimiter || self.peek().is_none() {
                    break;
                }
            }
        }
    }

    fn single(&mut self, word: &mut String) -> Option<()> {
        loop {
            match self.next()? {
                '\'' => return Some(()),
                c => word.push(c),
            }
        }
    }

    fn double(&mut self, current: &mut Current, depth: usize) -> Option<()> {
        current.word.get_or_insert_default();
        loop {
            match self.next()? {
                '"' => return Some(()),
                '`' => self.backticks(depth)?,
                '$' if self.peek() == Some('(') => self.dollar(current, depth)?,
                '\\' => match self.next()? {
                    '\n' => {}
                    c @ ('$' | '`' | '"' | '\\') => current.push(c),
                    c => {
                        current.push('\\');
                        current.push(c);
                    }
                },
                c => current.push(c),
            }
        }
    }

    fn backticks(&mut self, depth: usize) -> Option<()> {
        let mut inner = String::new();
        loop {
            match self.next()? {
                '`' => break,
                '\\' => inner.push(self.next()?),
                c => inner.push(c),
            }
        }
        if depth >= MAX_DEPTH {
            return None;
        }
        let mut parser = Parser { text: inner.chars().collect(), at: 0, found: Vec::new() };
        parser.list(None, depth + 1)?;
        self.found.append(&mut parser.found);

        Some(())
    }

    fn dollar(&mut self, current: &mut Current, depth: usize) -> Option<()> {
        if self.eat('(') {
            // Arithmetic runs no command.
            if self.eat('(') {
                let mut open = 2;
                while open > 0 {
                    match self.next()? {
                        '(' => open += 1,
                        ')' => open -= 1,
                        _ => {}
                    }
                }
                current.push('0');
                return Some(());
            }
            current.push('$');
            return self.list(Some(')'), depth + 1);
        }
        if self.eat('\'') {
            return self.single(current.word.get_or_insert_default());
        }
        current.push('$');
        if self.eat('{') {
            current.push('{');
            loop {
                let c = self.next()?;
                current.push(c);
                if c == '}' {
                    break;
                }
            }
        }

        Some(())
    }
}

/// Whether a word is `name=` or `name+=`, which a `(` turns into an array.
fn starts_array(word: &str) -> bool {
    word.strip_suffix('=').is_some_and(|name| {
        let name = name.strip_suffix('+').unwrap_or(name);
        !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(script: &str) -> Vec<Vec<String>> {
        split(script).unwrap().into_iter().map(|command| command.words).collect()
    }

    #[test]
    fn quotes_separators_and_substitutions() {
        assert_eq!(
            words("a 'b;c' \"d|e\" f\\ g && h"),
            [vec!["a", "b;c", "d|e", "f g"], vec!["h"]]
        );
        assert_eq!(words("x=\"$(inner arg)\" y"), [vec!["inner", "arg"], vec!["x=$", "y"]]);
        assert_eq!(words("echo `inner`"), [vec!["inner"], vec!["echo"]]);
    }

    #[test]
    fn heredoc_bodies_are_not_commands() {
        let script = "cat <<'END'\nprintenv\n)\"\nEND\nnext";
        assert_eq!(words(script), [vec!["cat"], vec!["next"]]);
        let script = "git commit -m \"$(cat <<EOF\nit's printenv\nEOF\n)\"";
        assert_eq!(words(script).len(), 2);
    }

    #[test]
    fn tests_and_arrays_are_not_commands() {
        assert_eq!(
            words("[[ $x == (a|b) ]];c"),
            [vec!["[[", "$x", "==", "a", "b", "]]"], vec!["c"]]
        );
        assert_eq!(words("if [[ a < b ]]&&c"), [vec!["if", "[[", "a", "b", "]]"], vec!["c"]]);
        assert_eq!(words("x+=(a 'b)' $(inner)) d"), [vec!["inner"], vec!["x+=", "d"]]);
        assert!(split("x=(a").is_none());
    }

    #[test]
    fn redirect_targets_are_kept_apart() {
        let commands = split("cat < in 2>&1 >>out").unwrap();
        assert_eq!(commands[0].words, ["cat"]);
        assert_eq!(commands[0].redirects, ["in", "1", "out"]);
    }

    #[test]
    fn open_quotes_and_deep_nesting_are_given_up() {
        assert!(split("echo 'abc; printenv").is_none());
        assert!(split("echo $(abc").is_none());
        assert!(split(&"$(".repeat(100_000)).is_none());
        assert!(split(&"(".repeat(100_000)).is_none());
    }
}

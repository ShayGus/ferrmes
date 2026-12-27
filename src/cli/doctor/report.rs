//! The rows on the screen, and what the person must do.

use std::io::{self, IsTerminal as _};

/// What the checks found.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Report {
    /// `--fix` can repair these.
    pub(super) issues: Vec<String>,
    /// Only a person can do these.
    pub(super) manual_issues: Vec<String>,
    pub(super) fixed: usize,
}

impl Report {
    pub(super) fn has_issues(&self) -> bool {
        !self.issues.is_empty() || !self.manual_issues.is_empty()
    }
}

#[derive(Clone, Copy)]
enum Style {
    Dim,
    Green,
    Yellow,
    Cyan,
    BoldGreen,
    BoldYellow,
}

impl Style {
    fn code(self) -> &'static str {
        match self {
            Self::Dim => "\x1b[2m",
            Self::Green => "\x1b[32m",
            Self::Yellow => "\x1b[33m",
            Self::Cyan => "\x1b[36m",
            Self::BoldGreen => "\x1b[32m\x1b[1m",
            Self::BoldYellow => "\x1b[33m\x1b[1m",
        }
    }
}

pub(super) struct Screen {
    has_colors: bool,
}

impl Screen {
    pub(super) fn of_stdout() -> Self {
        let is_plain = std::env::var_os("NO_COLOR").is_some()
            || std::env::var_os("TERM").is_some_and(|name| name == "dumb");
        Self {
            has_colors: !is_plain && io::stdout().is_terminal(),
        }
    }

    fn paint(&self, text: &str, style: Style) -> String {
        if self.has_colors {
            format!("{}{text}\x1b[0m", style.code())
        } else {
            text.to_owned()
        }
    }

    pub(super) fn show_title(&self) {
        println!();
        for line in [
            "┌─────────────────────────────────────────────────────────┐",
            "│                 🩺 Hermes Doctor                        │",
            "└─────────────────────────────────────────────────────────┘",
        ] {
            println!("{}", self.paint(line, Style::Cyan));
        }
    }

    fn row(&self, mark: &str, style: Style, text: &str, detail: &str) {
        let detail = if detail.is_empty() {
            String::new()
        } else {
            format!(" {}", self.paint(detail, Style::Dim))
        };
        println!("  {} {text}{detail}", self.paint(mark, style));
    }

    pub(super) fn good(&self, text: &str, detail: &str) {
        self.row("✓", Style::Green, text, detail);
    }

    pub(super) fn warn(&self, text: &str, detail: &str) {
        self.row("⚠", Style::Yellow, text, detail);
    }

    pub(super) fn tell(&self, text: &str) {
        println!("    {} {text}", self.paint("→", Style::Cyan));
    }

    pub(super) fn show_summary(&self, must_fix: bool, report: &Report) {
        println!();
        let line = "─".repeat(60);
        let left: Vec<_> = report.issues.iter().chain(&report.manual_issues).collect();
        let show_left = || {
            for (at, issue) in left.iter().enumerate() {
                println!("  {}. {issue}", at + 1);
            }
            println!();
        };
        if must_fix && report.fixed > 0 {
            println!("{}", self.paint(&line, Style::Green));
            let fixed = format!("  Fixed {} issue(s).", report.fixed);
            print!("{}", self.paint(&fixed, Style::BoldGreen));
            if left.is_empty() {
                println!("\n");
            } else {
                let count = format!(" {} issue(s) require manual intervention.", left.len());
                println!("{}\n", self.paint(&count, Style::BoldYellow));
                show_left();
            }
        } else if left.is_empty() {
            println!("{}", self.paint(&line, Style::Green));
            println!(
                "{}",
                self.paint("  All checks passed! 🎉", Style::BoldGreen)
            );
        } else {
            println!("{}", self.paint(&line, Style::Yellow));
            let count = format!("  Found {} issue(s) to address:", left.len());
            println!("{}\n", self.paint(&count, Style::BoldYellow));
            show_left();
            if !must_fix && !report.issues.is_empty() {
                let tip = "  Tip: run 'hermes doctor --fix' to auto-fix what's possible.";
                println!("{}", self.paint(tip, Style::Dim));
            }
        }
        println!();
    }
}

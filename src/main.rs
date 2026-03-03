use clap::{Parser, Subcommand};
use glob::glob;
use std::fs;
use std::path::Path;

const SYSTEM_PROMPT: &str = r#"You are a minimal coding agent. Available tools:
- read: Read file contents
- write: Write content to file (creates or overwrites)
- ls: List files in directory with optional mask
- grep: Search for pattern in files

Tasks:
1. Analyze user request
2. Use tools to accomplish the task
3. Report results"#;

#[derive(Parser)]
#[command(name = "mini-agent")]
#[command(about = "Minimal coding agent", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// System prompt (optional, has default)
    #[arg(long, default_value = SYSTEM_PROMPT)]
    system_prompt: String,
}

#[derive(Subcommand)]
enum Commands {
    /// Read a file
    Read {
        /// File path to read
        path: String,
    },
    /// Write content to a file
    Write {
        /// File path to write
        path: String,
        /// Content to write
        content: String,
    },
    /// Search for pattern in files
    Grep {
        /// Pattern to search
        pattern: String,
        /// Directory to search in (default: current dir)
        #[arg(default_value = ".")]
        path: String,
    },
    /// List files in directory
    Ls {
        /// Directory to list (default: current dir)
        #[arg(default_value = ".")]
        path: String,
        /// File mask (e.g., "*.rs", "*.txt")
        #[arg(default_value = "*")]
        mask: String,
    },
}

fn main() {
    let cli = Cli::parse();

    println!("=== Mini Coding Agent ===");
    println!("System: {}\n", cli.system_prompt);

    match cli.command {
        Commands::Read { path } => {
            match fs::read_to_string(&path) {
                Ok(content) => {
                    println!("=== File: {} ===", path);
                    println!("{}", content);
                }
                Err(e) => eprintln!("Error reading file '{}': {}", path, e),
            }
        }
        Commands::Write { path, content } => {
            // Create parent directories if needed
            if let Some(parent) = Path::new(&path).parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = fs::create_dir_all(parent);
                }
            }
            match fs::write(&path, &content) {
                Ok(_) => println!("Successfully wrote to '{}'", path),
                Err(e) => eprintln!("Error writing to '{}': {}", path, e),
            }
        }
        Commands::Grep { pattern, path } => {
            println!("Searching for '{}' in '{}'\n", pattern, path);
            grep_recursive(&path, &pattern);
        }
        Commands::Ls { path, mask } => {
            println!("=== Files in '{}' matching '{}' ===\n", path, mask);
            list_files(&path, &mask);
        }
    }
}

fn grep_recursive(dir: &str, pattern: &str) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                // Skip hidden directories and target/debug
                if let Some(name) = path.file_name() {
                    let name_str = name.to_string_lossy();
                    if !name_str.starts_with('.') && name_str != "target" {
                        grep_recursive(&path.to_string_lossy(), pattern);
                    }
                }
            } else if let Some(ext) = path.extension() {
                // Search in text files
                let ext_str = ext.to_string_lossy().to_lowercase();
                if ["rs", "toml", "json", "md", "txt", "js", "ts", "py"].contains(&ext_str.as_str()) {
                    if let Ok(content) = fs::read_to_string(&path) {
                        for (i, line) in content.lines().enumerate() {
                            if line.contains(pattern) {
                                println!("{}:{}: {}", path.display(), i + 1, line);
                            }
                        }
                    }
                }
            }
        }
    }
}

fn list_files(dir: &str, mask: &str) {
    let pattern = if mask.contains('/') || mask.contains('\\') {
        mask.to_string()
    } else if mask == "*" {
        format!("{}/*", dir)
    } else {
        format!("{}/**/{}*", dir, mask.replace("*", ""))
    };
    
    // Try glob pattern first
    let mut found = false;
    if let Ok(paths) = glob(&pattern) {
        for path in paths.flatten() {
            if let Some(name) = path.file_name() {
                let file_type = if path.is_dir() { "[DIR]" } else { "[FILE]" };
                println!("{} {}", file_type, name.to_string_lossy());
                found = true;
            }
        }
    }
    
    // Fallback: simple directory listing
    if !found {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let file_type = if path.is_dir() { "[DIR]" } else { "[FILE]" };
                println!("{} {}", file_type, name);
            }
        }
    }
}

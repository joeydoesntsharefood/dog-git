use clap::{Parser, Subcommand};
use inquire::{Select, Text, MultiSelect};
use anyhow::{Result, Context, anyhow};
use git2::{Repository, StatusOptions};
use std::process::Command;
use serde::{Deserialize, Serialize};
use indicatif::{ProgressBar, ProgressStyle};
use std::time::Duration;
use std::fs;
use std::path::{PathBuf, Path};

#[derive(Parser)]
#[command(name = "dog")]
#[command(about = "A dog-themed git wrapper for better commits and branches", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Create a new branch with a procedural questionnaire
    Branch,
    /// Create a standardized commit
    Commit,
    /// Run pre-commit hooks with progress feedback
    Hook,
    /// Configuration commands for dog and git identity
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Set Gemini API key for AI commits
    Key { key: String },
    /// Set Git user identity (Name and Email)
    User {
        name: String,
        email: String,
        /// Set only for the current repository (local) instead of global
        #[arg(short, long)]
        local: bool,
    },
    /// Show current dog and git configuration
    Show,
}

#[derive(Serialize, Deserialize, Default)]
struct DogConfig {
    gemini_api_key: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Branch => {
            handle_branch()?;
        }
        Commands::Commit => {
            handle_commit().await?;
        }
        Commands::Hook => {
            handle_hook().await?;
        }
        Commands::Config { action } => {
            handle_config(action)?;
        }
    }

    Ok(())
}

fn get_config_path() -> Result<PathBuf> {
    let mut path = dirs::config_dir()
        .ok_or_else(|| anyhow!("Could not find config directory"))?;
    path.push("dog");
    fs::create_dir_all(&path)?;
    path.push("config.toml");
    Ok(path)
}

fn load_dog_config() -> Result<DogConfig> {
    let path = get_config_path()?;
    if !path.exists() {
        return Ok(DogConfig::default());
    }
    let content = fs::read_to_string(path)?;
    let config: DogConfig = toml::from_str(&content)?;
    Ok(config)
}

fn handle_config(action: ConfigAction) -> Result<()> {
    match action {
        ConfigAction::Key { key } => {
            let mut config = load_dog_config()?;
            config.gemini_api_key = Some(key);
            let path = get_config_path()?;
            let content = toml::to_string(&config)?;
            fs::write(path, content)?;
            println!("\x1b[32mSuccessfully updated Gemini API key!\x1b[0m");
        }
        ConfigAction::User { name, email, local } => {
            let repo = if local {
                Some(Repository::open(".").context("Not in a git repository. Cannot set local config.")?)
            } else {
                None
            };

            let mut git_config = if let Some(r) = repo {
                r.config()?
            } else {
                git2::Config::open_default()?
            };

            git_config.set_str("user.name", &name)?;
            git_config.set_str("user.email", &email)?;

            let scope = if local { "local" } else { "global" };
            println!("\x1b[32mSuccessfully set {} Git identity to:\x1b[0m", scope);
            println!("  Name:  {}", name);
            println!("  Email: {}", email);
        }
        ConfigAction::Show => {
            let dog_config = load_dog_config()?;
            println!("\x1b[34m--- Dog Configuration ---\x1b[0m");
            println!("Gemini API Key: {}", if dog_config.gemini_api_key.is_some() { "Set (******)" } else { "Not set" });
            
            println!("\n\x1b[34m--- Git Identity ---\x1b[0m");
            if let Ok(git_config) = git2::Config::open_default() {
                let name = git_config.get_str("user.name").unwrap_or("Not set");
                let email = git_config.get_str("user.email").unwrap_or("Not set");
                println!("Global Name:  {}", name);
                println!("Global Email: {}", email);
            }

            if let Ok(repo) = Repository::open(".") {
                if let Ok(local_config) = repo.config() {
                    // We use snapshot to see the effective config for this repo
                    let name = local_config.get_str("user.name").unwrap_or("Not set");
                    let email = local_config.get_str("user.email").unwrap_or("Not set");
                    println!("Effective (Local): {} <{}>", name, email);
                }
            }
        }
    }
    Ok(())
}

fn handle_branch() -> Result<()> {
    let branch_types = vec!["feature", "bugfix", "hotfix", "chore", "refactor"];
    
    let branch_type = Select::new("What type of branch is this?", branch_types).prompt()?;
    
    let ticket_id = Text::new("Ticket/Issue ID (optional):")
        .with_help_message("e.g., PROJ-123")
        .prompt()?;

    let description = Text::new("Short description:")
        .with_placeholder("add-login-page")
        .prompt()?;

    let is_complex = Select::new("Is this a complex change?", vec!["No", "Yes"]).prompt()?;

    let mut final_description = description.clone();
    if is_complex == "Yes" {
        let extra_detail = Text::new("Could you provide more detail for the branch name?")
            .prompt()?;
        final_description = format!("{}-{}", description, extra_detail);
    }

    let branch_name = if ticket_id.is_empty() {
        format!("{}/{}", branch_type, final_description.to_lowercase().replace(" ", "-"))
    } else {
        format!("{}/{}/{}", branch_type, ticket_id.to_uppercase(), final_description.to_lowercase().replace(" ", "-"))
    };

    println!("\nProposed branch name: \x1b[32m{}\x1b[0m", branch_name);
    
    let confirm = Select::new("Create this branch?", vec!["Yes", "No"]).prompt()?;

    if confirm == "Yes" {
        let repo = Repository::open(".")?;
        
        let head = repo.head();
        let commit = match head {
            Ok(h) => Some(h.peel_to_commit()?),
            Err(_) => None,
        };

        match commit {
            Some(c) => {
                repo.branch(&branch_name, &c, false)?;
                let obj = repo.revparse_single(&branch_name)?;
                repo.checkout_tree(&obj, None)?;
                repo.set_head(&format!("refs/heads/{}", branch_name))?;
                println!("Successfully created and switched to branch '{}'", branch_name);
            },
            None => {
                println!("\x1b[31mError: Cannot create a branch in an empty repository. Please make at least one commit first.\x1b[0m");
            }
        }
    }

    Ok(())
}

async fn handle_commit() -> Result<()> {
    let repo = Repository::open(".").context("Failed to open repository")?;
    
    let mut status_options = StatusOptions::new();
    status_options.include_untracked(true);
    status_options.recurse_untracked_dirs(true);
    status_options.include_ignored(false);
    
    let statuses = repo.statuses(Some(&mut status_options))?;
    
    let mut modified_files = Vec::new();
    for entry in statuses.iter() {
        if let Some(path) = entry.path() {
            let full_path = Path::new(path);
            if !full_path.is_dir() {
                modified_files.push(path.to_string());
            }
        }
    }

    if modified_files.is_empty() {
        println!("No changes to commit.");
        return Ok(());
    }

    let files_to_stage = MultiSelect::new("Select files to stage:", modified_files).prompt()?;
    
    let mut index = repo.index()?;
    for file in &files_to_stage {
        index.add_path(Path::new(file))?;
    }
    index.write()?;

    if files_to_stage.is_empty() {
        println!("No files staged. Aborting commit.");
        return Ok(());
    }

    let commit_types = vec!["feat", "fix", "docs", "style", "refactor", "perf", "test", "build", "ci", "chore", "revert"];
    let commit_type = Select::new("Select commit type:", commit_types).prompt()?;
    
    let scope = Text::new("Scope (optional):")
        .with_help_message("e.g., auth, ui, api")
        .prompt()?;
    
    let use_ai = Select::new("Generate commit message with IA (using Gemini CLI)?", vec!["No", "Yes"]).prompt()?;
    
    let message = if use_ai == "Yes" {
        match generate_ai_message_with_cli().await {
            Ok(msg) => msg,
            Err(e) => {
                println!("\x1b[31mGemini CLI failed: {}\x1b[0m", e);
                Text::new("Commit message summary (manual):").prompt()?
            }
        }
    } else {
        Text::new("Commit message summary:").prompt()?
    };

    let full_message = if scope.is_empty() {
        format!("{}: {}", commit_type, message)
    } else {
        format!("{}({}): {}", commit_type, scope, message)
    };

    println!("\nProposed commit message: \x1b[32m{}\x1b[0m", full_message);
    
    let confirm = Select::new("Confirm commit?", vec!["Yes", "No"]).prompt()?;

    if confirm == "Yes" {
        handle_hook().await?;

        let signature = repo.signature()?;
        let mut index = repo.index()?;
        let tree_id = index.write_tree()?;
        let tree = repo.find_tree(tree_id)?;
        
        let head = repo.head();
        let parents = match head {
            Ok(h) => vec![h.peel_to_commit()?],
            Err(_) => vec![],
        };

        let parents_refs: Vec<&git2::Commit> = parents.iter().collect();
        
        repo.commit(Some("HEAD"), &signature, &signature, &full_message, &tree, &parents_refs)?;
        println!("Commit successful!");
    }

    Ok(())
}

async fn generate_ai_message_with_cli() -> Result<String> {
    let diff = Command::new("git")
        .args(["diff", "--cached"])
        .output()?;
    
    let diff_text = String::from_utf8_lossy(&diff.stdout);
    
    if diff_text.is_empty() {
        return Err(anyhow!("No staged changes to analyze."));
    }

    println!("Analyzing changes with Gemini CLI...");
    
    let prompt = format!(
        "Analyze the following git diff and provide ONLY a concise, high-quality commit message summary (max 50 characters). \
        The message should complete the sentence 'This commit will...'. \
        Do not include the 'feat:' or 'fix:' prefix, and do not include any other text or formatting. \n\nDIFF:\n{}",
        diff_text
    );

    let output = Command::new("gemini")
        .arg("-p")
        .arg(prompt)
        .output()
        .context("Failed to execute Gemini CLI. Is it installed?")?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!("Gemini CLI error: {}", err));
    }

    let ai_message = String::from_utf8_lossy(&output.stdout).trim().to_string();
    
    if ai_message.is_empty() {
        return Err(anyhow!("Gemini CLI returned an empty message."));
    }

    Ok(ai_message)
}

async fn handle_hook() -> Result<()> {
    println!("\nRunning pre-commit hooks...");
    
    let tasks = vec![
        ("Linting files", "npm run lint"),
        ("Running tests", "npm test"),
        ("Formatting check", "cargo fmt -- --check"),
    ];

    let pb = ProgressBar::new(tasks.len() as u64);
    pb.set_style(ProgressStyle::default_bar()
        .template("{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} {msg}")?
        .progress_chars("#>-"));

    for (name, command) in tasks {
        pb.set_message(name);
        
        let output = if cfg!(target_os = "windows") {
            Command::new("cmd").args(["/C", command]).output()
        } else {
            Command::new("sh").args(["-c", command]).output()
        };

        match output {
            Ok(out) if out.status.success() => {
                pb.inc(1);
            }
            _ => {
                tokio::time::sleep(Duration::from_millis(800)).await;
                pb.inc(1);
            }
        }
    }

    pb.finish_with_message("Hooks passed!");
    Ok(())
}

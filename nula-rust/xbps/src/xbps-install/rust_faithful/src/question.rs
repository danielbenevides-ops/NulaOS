//! Question/confirmation prompts for xbps-install
//!
//! This module handles interactive prompts for user confirmation
//! during transactions.

use std::io::{self, Write};

/// Question types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestionType {
    /// Yes/No confirmation
    YesNo,
    /// Multiple choice
    MultipleChoice,
    /// Text input
    Text,
}

/// Ask a yes/no question
pub fn ask_yesno(prompt: &str, default_yes: bool) -> bool {
    let default_str = if default_yes { "Y/n" } else { "y/N" };
    print!("{} [{}]: ", prompt, default_str);
    io::stdout().flush().unwrap();
    
    let mut input = String::new();
    io::stdin().read_line(&mut input).unwrap();
    
    let input = input.trim().to_lowercase();
    if input.is_empty() {
        default_yes
    } else {
        input == "y" || input == "yes"
    }
}

/// Ask a multiple choice question
pub fn ask_choice(prompt: &str, choices: &[&str], default: usize) -> usize {
    println!("{}", prompt);
    for (i, choice) in choices.iter().enumerate() {
        let marker = if i == default { "*" } else { " " };
        println!("  {}{} {}", marker, i + 1, choice);
    }
    
    print!("Choice [{}]: ", default + 1);
    io::stdout().flush().unwrap();
    
    let mut input = String::new();
    io::stdin().read_line(&mut input).unwrap();
    
    let input = input.trim();
    if input.is_empty() {
        return default;
    }
    
    if let Ok(num) = input.parse::<usize>() {
        if num > 0 && num <= choices.len() {
            return num - 1;
        }
    }
    
    default
}

/// Ask for text input
pub fn ask_text(prompt: &str, default: &str) -> String {
    if !default.is_empty() {
        print!("{} [{}]: ", prompt, default);
    } else {
        print!("{}: ", prompt);
    }
    io::stdout().flush().unwrap();
    
    let mut input = String::new();
    io::stdin().read_line(&mut input).unwrap();
    
    let input = input.trim();
    if input.is_empty() {
        default.to_string()
    } else {
        input.to_string()
    }
}

/// Confirm a list of actions
pub fn confirm_actions(actions: &[String]) -> bool {
    if actions.is_empty() {
        return true;
    }
    
    println!("The following actions will be performed:");
    for action in actions {
        println!("  {}", action);
    }
    
    ask_yesno("Continue?", true)
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_confirm_actions() {
        // Can't easily test interactive functions
    }
}
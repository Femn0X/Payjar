use ::payjar::payjar;
mod project_cli;

use std::env;
use std::io::{self, Write};

fn cli() {
    println!("Payjar {} cli", env!("CARGO_PKG_VERSION"));
    // Bugfix: this used to call `payjar::interpret(...)` for every single
    // line, which builds a brand-new interpreter Env from scratch each time
    // -- so every variable, function, and class typed in a previous line was
    // silently thrown away. Keeping one Env alive for the whole session
    // (and running each line/block against it with `interpret_repl`) is
    // what makes the CLI actually save variables between inputs.
    let mut env = payjar::Env::new();
    let mut multiline = false;
    let mut block = String::new();

    loop {
        if multiline { print!("... "); } else { print!(">>> "); }
        io::stdout().flush().unwrap();

        let mut input = String::new();
        if !matches!(io::stdin().read_line(&mut input), Ok(n) if n > 0) {
            println!();
            break;
        }

        let line = input.trim();

        if multiline {
            if line.is_empty() {
                payjar::interpret_repl(
                    &mut env,
                    &format!("public class main(@self){{ {} }}", block),
                    false,
                );
                block.clear();
                multiline = false;
            } else {
                block.push_str(line);
                block.push('\n');
            }
            continue;
        }

        if line == "exit()" || line == "quit()" {
            println!("Bye.");
            break;
        }

        // Multiline starters — buffer rather than execute immediately
        if line.starts_with("func ")
            || line.starts_with("async ")
            || line.starts_with("class ")
            || line.starts_with("if ")
            || line.starts_with("for ")
            || line.starts_with("while ")
        {
            multiline = true;
            block.push_str(line);
            block.push('\n');
            continue;
        }

        if !line.is_empty() {
            payjar::interpret_repl(
                &mut env,
                &format!("public class main(@self){{ {} }}", line),
                false,
            );
        }
    }
}

fn main() {
    payjar::install_cli_panic_hook();
    // Initialise the GUI channel BEFORE spawning any threads.
    payjar::gui_channel::init();

    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        payjar::print_usage_pjc();
        return;
    }

    let result: Result<(), String> = match args[1].as_str() {
        "cli" if args.len() == 2 => { cli(); Ok(()) }
        "version" | "--version" if args.len() == 2 => { println!("{}", env!("CARGO_PKG_VERSION")); Ok(()) }
        "help" | "--help" if args.len() == 2 => { payjar::print_usage_pjc(); Ok(()) }
        "init" => project_cli::scaffold("init", &args[2..]),
        "new" => project_cli::scaffold("create", &args[2..]),
        "run" | "check" => project_command(&args[1], &args[2..]),
        "build" => Err("native project compilation is not implemented; use PJC check or PJC run".into()),
        _ => Err("unknown command; direct file execution is no longer supported. Use PJC run (see PJC help).".into()),
    };
    if let Err(message) = result { eprintln!("PJC: {message}"); std::process::exit(1); }
}

fn project_command(command: &str, args: &[String]) -> Result<(), String> {
    let mut release = false;
    let mut bin = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--release" => release = true,
            "--bin" if bin.is_none() => {
                i += 1;
                bin = Some(args.get(i).ok_or("--bin requires a target name")?.as_str());
            }
            arg => return Err(format!("unknown option {arg}")),
        }
        i += 1;
    }
    let project = project_cli::Project::load(release)?;
    if command == "run" {
        let target = project.binary(bin)?.clone();
        let path = target.path.to_str().ok_or("target path is not valid UTF-8")?.to_owned();
        env::set_current_dir(&project.root).map_err(|e| e.to_string())?;
        let root = project.root;
        let debug = project.debug;
        let handle = std::thread::spawn(move || payjar::interpret_project_file(&path, debug, &root));
        run_gui_loop(handle);
    } else {
        let targets = if let Some(bin) = bin { vec![project.binary(Some(bin))?] } else { project.targets.iter().collect() };
        for target in targets {
            payjar::check_project_file(&target.path, target.library)?;
            println!("Checked {}", target.name);
        }
    }
    Ok(())
}

/// Pumps GUI requests on the main thread until the interpreter thread finishes.
/// Uses `drain_one`'s internal condvar sleep to avoid spinning at 100 % CPU.
fn run_gui_loop(handle: std::thread::JoinHandle<()>) {
    loop {
        payjar::gui_channel::drain_one();

        if handle.is_finished() {
            // Drain any final requests queued just before the thread exited.
            while payjar::gui_channel::drain_one() {}
            if handle.join().is_err() { std::process::exit(1); }
            return;
        }
    }
}

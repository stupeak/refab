use anyhow::{anyhow, Result};
use std::env;
use std::io::{Read, Write};
use std::net::TcpStream;

use refab::{
    app::App,
    plugin_installer::{
        install_plugin, installed_plugin_version, is_plugin_current, is_plugin_installed,
    },
    server::{helper_port, run_helper, status_payload, DEFAULT_PORT},
    version::CLI_VERSION,
};

#[derive(Debug, Default)]
struct RunOptions {
    port: Option<u16>,
    plugin_check: bool,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let Some(command) = args.first() else {
        print_usage();
        return Ok(());
    };

    match command.as_str() {
        "--version" | "-V" | "version" => {
            println!("refab {CLI_VERSION}");
            Ok(())
        }
        "--help" | "-h" | "help" => {
            print_usage();
            Ok(())
        }
        "stop" => stop_helper(None),
        "install-plugin" => {
            let path = install_plugin()?;
            println!("Installed Refab plugin to {}", path.display());
            println!("Restart Roblox Studio if it is already open.");
            Ok(())
        }
        "run" | "r" => run_command(&args[1..]),
        "status" => status_command(&args[1..]),
        "scan" => scan_command(&args[1..]),
        "repair" => repair_command(&args[1..]),
        "places" | "ls" => places_command(&args[1..]),
        "config" => config_command(&args[1..]),
        _ => Err(anyhow!(
            "unknown command: {command}\nusage: refab run|install-plugin|places|status|scan|repair|version|stop"
        )),
    }
}

fn run_command(args: &[String]) -> Result<()> {
    let options = parse_run_options(args)?;

    if options.plugin_check {
        ensure_plugin_ready()?;
    }

    let app = App::discover_configured(env::current_dir()?)?;
    app.ensure_project_folders()?;

    let port = options.port.unwrap_or_else(helper_port);
    run_helper(app, port)
}

fn status_command(args: &[String]) -> Result<()> {
    for arg in args {
        if arg == "--json" {
            continue;
        }
        return Err(anyhow!("usage: refab status [--json]"));
    }

    let app = App::discover_configured(env::current_dir()?)?;
    print_json(&status_payload(&app)?)
}

fn scan_command(args: &[String]) -> Result<()> {
    for arg in args {
        if arg == "--json" {
            continue;
        }
        return Err(anyhow!("usage: refab scan [--json]"));
    }

    let app = App::discover_configured(env::current_dir()?)?;
    print_json(&serde_json::json!({
        "ok": true,
        "currentPlace": app.active_place.as_ref().map(|place| place.name.clone()),
        "allPlaces": app.all_places,
        "assets": app.scan_assets()?,
    }))
}

fn repair_command(args: &[String]) -> Result<()> {
    let mut check_only = false;
    let mut json = false;

    for arg in args {
        match arg.as_str() {
            "--check" => check_only = true,
            "--json" => json = true,
            _ => return Err(anyhow!("usage: refab repair [--check] [--json]")),
        }
    }

    let app = App::discover_configured(env::current_dir()?)?;
    let report = app.repair_metadata(check_only)?;

    if json {
        return print_json(&serde_json::to_value(report)?);
    }

    if check_only {
        println!(
            "Checked {} asset(s). missing: {}, orphan: {}, invalid: {}, changed: {}.",
            report.checked, report.missing, report.orphan, report.invalid, report.changed
        );
    } else {
        println!(
            "Checked {} asset(s). Created {} and updated {} Refab metadata file(s).",
            report.checked, report.created, report.updated
        );
        if report.orphan > 0 {
            println!(
                "Found {} orphan metadata file(s). Refab did not delete them.",
                report.orphan
            );
        }
    }

    for asset in report.assets {
        let action = if asset.created {
            "created"
        } else if asset.updated {
            "updated"
        } else {
            asset.kind.as_str()
        };
        println!("  {action}: {}", asset.source);
    }

    Ok(())
}

fn places_command(args: &[String]) -> Result<()> {
    if args.iter().any(|arg| arg != "--json") {
        return Err(anyhow!("usage: refab places [--json]"));
    }

    let app = App::discover_configured(env::current_dir()?)?;
    if args.iter().any(|arg| arg == "--json") {
        return print_json(&serde_json::json!({
            "ok": true,
            "places": app.places.iter().map(|place| serde_json::json!({
                "name": place.name,
                "root": place.root,
                "placeId": place.place_id,
            })).collect::<Vec<_>>(),
        }));
    }

    println!("Configured places");
    println!();
    for place in &app.places {
        println!("  {}", place.name);
        println!("    root: {}", place.root.display());
        if let Some(place_id) = place.place_id {
            println!("    place_id: {place_id}");
        }
        println!();
    }
    Ok(())
}

fn config_command(args: &[String]) -> Result<()> {
    if args.iter().any(|arg| arg != "--json") {
        return Err(anyhow!("usage: refab config [--json]"));
    }
    let app = App::discover_configured(env::current_dir()?)?;
    print_json(&status_payload(&app)?)
}

fn parse_run_options(args: &[String]) -> Result<RunOptions> {
    let mut options = RunOptions {
        plugin_check: true,
        ..RunOptions::default()
    };
    let mut index = 0;

    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--" => {
                if index + 1 < args.len() {
                    return Err(anyhow!("`refab run` does not take positional arguments."));
                }
                break;
            }
            "--all" => {
                return Err(anyhow!(
                    "`refab run` loads all configured places automatically."
                ))
            }
            "--no-plugin-check" => options.plugin_check = false,
            "--plugin-check" => options.plugin_check = true,
            "-p" | "--port" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| anyhow!("{arg} requires <PORT>"))?;
                options.port = Some(parse_port(value)?);
                index += 1;
            }
            value if value.starts_with("--port=") => {
                let port = value.trim_start_matches("--port=");
                options.port = Some(parse_port(port)?);
            }
            value if value.starts_with('-') => return Err(anyhow!("unknown run option: {value}")),
            value => {
                return Err(anyhow!(
                    "`refab run` does not take a place argument anymore: {value}"
                ))
            }
        }
        index += 1;
    }

    Ok(options)
}

fn parse_port(value: &str) -> Result<u16> {
    value
        .parse::<u16>()
        .map_err(|_| anyhow!("invalid port: {value}"))
}

fn ensure_plugin_ready() -> Result<()> {
    if is_plugin_current() {
        println!("Refab Studio plugin v{CLI_VERSION} is installed.");
        return Ok(());
    }

    if is_plugin_installed() {
        if let Some(version) = installed_plugin_version() {
            println!("Refab Studio plugin v{version} is installed. Updating to v{CLI_VERSION}.");
        } else {
            println!("Refab Studio plugin is installed. Run `refab install-plugin` to force reinstall if Studio is using an older plugin.");
            return Ok(());
        }
    } else {
        println!("Refab Studio plugin is not installed. Installing it now.");
    }

    let path = install_plugin()?;
    println!("Installed Refab plugin to {}", path.display());
    Ok(())
}

fn print_usage() {
    println!("Refab asset workflow CLI for Roblox projects");
    println!();
    println!("Usage:");
    println!("  refab [OPTIONS] <COMMAND>");
    println!();
    println!("Commands:");
    println!("  run               Start Refab sync server");
    println!("  r                 Alias for run");
    println!("  install-plugin    Install or update Studio plugin");
    println!("  places            List configured places");
    println!("  ls                Alias for places");
    println!("  status            Print project status as JSON");
    println!("  scan              List local Refab content as JSON");
    println!("  repair            Create missing .refab.json metadata files");
    println!("  config            Print resolved config as JSON");
    println!("  stop              Stop running server");
    println!("  version           Print the Refab CLI version");
    println!("  help              Print help");
    println!();
    println!("Run options:");
    println!("  -p, --port <PORT>      Port to listen on");
    println!("  --no-plugin-check      Skip plugin install check");
    println!();
    println!("Repair options:");
    println!("  --check                Report missing metadata without writing files");
    println!();
    println!("Options:");
    println!("  -h, --help             Print help");
    println!("  -V, --version          Print version");
    println!();
    println!("Default port: {DEFAULT_PORT}");
}

fn stop_helper(port: Option<u16>) -> Result<()> {
    let port = port.unwrap_or_else(helper_port);
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|_| anyhow!("Refab is not running on 127.0.0.1:{port}"))?;
    stream.write_all(
        b"POST /shutdown HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    )?;

    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    if response.starts_with("HTTP/1.1 200") || response.starts_with("HTTP/1.0 200") {
        println!("Refab stopped");
        Ok(())
    } else {
        Err(anyhow!("Refab refused to stop"))
    }
}

fn print_json(payload: &serde_json::Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(payload)?);
    Ok(())
}

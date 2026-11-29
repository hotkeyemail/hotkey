use std::collections::HashMap;
use std::future::Future;
use std::process::ExitCode;

use glyphs::build_info::BUILD;
use glyphs::config::Config;

const USAGE: &str = "\
glyphs: sender icon server

Settings come from GLYPHS_* environment variables or the matching flags, for
example --bind=127.0.0.1:8080 for GLYPHS_BIND. Flags win over the environment.
Prefer the environment for GLYPHS_OPS_TOKEN and GLYPHS_OTLP_TOKEN: flags are
visible to other users.

  --bind, --ops-bind, --ops-token, --client-product, --contact-url,
  --trusted-proxy-header, --cache-max-entries, --cache-max-mb,
  --max-concurrent-lookups, --rate-per-minute, --rate-tracked-clients,
  --max-connections, --fetch-connect-secs, --fetch-total-secs, --dns-timeout-secs,
  --dns-servers, --otlp-endpoint, --otlp-token

--version prints the release version and source commit.

See docs/services/glyphs.md for the meaning and defaults of each setting.
";

/// Maps `--some-flag value` and `--some-flag=value` to `GLYPHS_SOME_FLAG`.
fn flags(args: impl Iterator<Item = String>) -> Result<HashMap<String, String>, String> {
    let mut settings = HashMap::new();
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        let Some(flag) = arg.strip_prefix("--") else {
            return Err(format!("unexpected argument {arg:?}"));
        };
        let (name, value) = match flag.split_once('=') {
            Some((name, value)) => (name, value.to_owned()),
            None => (
                flag,
                args.next()
                    .ok_or_else(|| format!("--{flag} needs a value"))?,
            ),
        };
        if !matches!(
            name,
            "bind"
                | "ops-bind"
                | "ops-token"
                | "client-product"
                | "contact-url"
                | "trusted-proxy-header"
                | "cache-max-entries"
                | "cache-max-mb"
                | "max-concurrent-lookups"
                | "rate-per-minute"
                | "rate-tracked-clients"
                | "max-connections"
                | "fetch-connect-secs"
                | "fetch-total-secs"
                | "dns-timeout-secs"
                | "dns-servers"
                | "otlp-endpoint"
                | "otlp-token"
        ) {
            return Err(format!("unknown flag --{name}"));
        }
        settings.insert(
            format!("GLYPHS_{}", name.to_ascii_uppercase().replace('-', "_")),
            value,
        );
    }
    Ok(settings)
}

fn shutdown_signal() -> impl Future<Output = ()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{Signal, SignalKind, signal};
        async fn received(stream: std::io::Result<Signal>) {
            match stream {
                Ok(mut stream) => {
                    stream.recv().await;
                }
                Err(_) => std::future::pending::<()>().await,
            }
        }
        let interrupt = signal(SignalKind::interrupt());
        let terminate = signal(SignalKind::terminate());
        async move {
            tokio::select! {
                () = received(interrupt) => {}
                () = received(terminate) => {}
            }
        }
    }
    #[cfg(not(unix))]
    {
        async {
            let _ = tokio::signal::ctrl_c().await;
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--version") {
        println!("glyphs {} {}", BUILD.version, BUILD.commit);
        return ExitCode::SUCCESS;
    }
    let overrides = match flags(args.into_iter()) {
        Ok(overrides) => overrides,
        Err(message) => {
            eprintln!("glyphs: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let config = match Config::from_settings(|name| {
        overrides
            .get(name)
            .cloned()
            .or_else(|| std::env::var(name).ok())
    }) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("glyphs: invalid configuration: {error}");
            return ExitCode::from(2);
        }
    };
    match glyphs::app::run(config, shutdown_signal()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("glyphs: cannot start: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::flags;
    #[test]
    fn validates_names_and_accepts_both_value_syntaxes() {
        assert!(flags(["--rate-per-minut=10".to_owned()].into_iter()).is_err());
        let settings = flags(
            ["--rate-per-minute=10", "--bind", "127.0.0.1:9000"]
                .map(str::to_owned)
                .into_iter(),
        )
        .expect("valid flags");
        assert_eq!(settings["GLYPHS_RATE_PER_MINUTE"], "10");
        assert_eq!(settings["GLYPHS_BIND"], "127.0.0.1:9000");
    }
}

#![windows_subsystem = "windows"]
mod desktop;
#[cfg(test)]
mod live;
mod merge;
mod options;
mod shell;

use options::{xml, Options};
use shell::ShellTabs;
use std::{env, fs, process::ExitCode, time::Instant};
type Result<T> = std::result::Result<T, &'static str>;

fn execute(options: &Options) -> Result<u8> {
    let Some(_session) = desktop::Session::start()? else {
        return Ok(0);
    };
    let visible = merge::select(desktop::windows()?, options.windows.as_deref());
    let shell = ShellTabs::connect()?;
    if let Some(path) = &options.inspect {
        let mut body = String::from("<tabs>");
        for (frame, original) in shell.snapshot(&visible)? {
            body.push_str(&format!(
                r#"<tab window="{}" handle="{}" path="{}"/>"#,
                frame.0 as usize,
                original.tab.handle.0 as usize,
                xml(&original.path.to_string())
            ));
        }
        body.push_str("</tabs>");
        fs::write(path, body).map_err(|_| "Cannot write the tab list.")?;
        return Ok(0);
    }
    let start = Instant::now();
    let mut stats = merge::Stats::default();
    let outcome = merge::run(&shell, &visible, options.frontmost, &mut stats, &mut |_| {
        Ok(())
    });
    let partial = outcome.is_err() || stats.skipped != 0;
    if let Some(path) = &options.report {
        let error = outcome
            .err()
            .map(|s| format!("<error>{}</error>", xml(s)))
            .unwrap_or_default();
        let body = format!(
            r#"<result closedWindows="{}" copiedTabs="{}" skippedWindows="{}" elapsedMilliseconds="{}" folderReads="{}">{error}</result>"#,
            stats.closed,
            stats.copied,
            stats.skipped,
            start.elapsed().as_millis(),
            shell.reads.get()
        );
        fs::write(path, body).map_err(|_| "Cannot write the report.")?;
    } else if partial {
        desktop::show_error(outcome.err().unwrap_or(
            "Some windows were still loading or could not be verified. They were kept open.",
        ));
    }
    Ok(if partial { 2 } else { 0 })
}
fn main() -> ExitCode {
    let options = Options::parse(env::args_os().skip(1));
    let Ok(options) = options else {
        return ExitCode::FAILURE;
    };
    match execute(&options) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            if let Some(path) = options.report {
                let _ = fs::write(
                    path,
                    format!("<result><error>{}</error></result>", xml(message)),
                );
            } else {
                desktop::show_error(message)
            }
            ExitCode::FAILURE
        }
    }
}

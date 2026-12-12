use crate::Result;
use std::{ffi::OsString, path::PathBuf};
use windows::Win32::Foundation::HWND;

#[derive(Default)]
pub struct Options {
    pub report: Option<PathBuf>,
    pub inspect: Option<PathBuf>,
    pub windows: Option<Vec<HWND>>,
    pub frontmost: bool,
    pub most_tabs: bool,
}

impl Options {
    pub fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Self> {
        let mut result = Self::default();
        let invalid = "Invalid Explorer Merge arguments.";
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--frontmost") if !result.most_tabs => result.frontmost = true,
                Some("--most-tabs") if !result.frontmost => result.most_tabs = true,
                Some("--windows") if result.windows.is_none() => {
                    let ids = args.next().ok_or(invalid)?;
                    let mut list = Vec::new();
                    for token in ids.to_str().ok_or(invalid)?.split(',') {
                        let n = token.parse::<usize>().map_err(|_| invalid)?;
                        if n == 0 {
                            return Err(invalid);
                        }
                        let id = HWND(n as _);
                        if !list.contains(&id) {
                            list.push(id);
                        }
                    }
                    result.windows = Some(list);
                }
                Some("--inspect" | "--report")
                    if result.report.is_none() && result.inspect.is_none() =>
                {
                    let path = args.next().ok_or(invalid)?;
                    if path.is_empty() || path.to_string_lossy().starts_with("--") {
                        return Err(invalid);
                    }
                    if arg == "--report" {
                        result.report = Some(path.into())
                    } else {
                        result.inspect = Some(path.into())
                    }
                }
                _ => return Err(invalid),
            }
        }
        if result.windows.is_some() && !result.most_tabs {
            result.frontmost = true;
        }
        Ok(result)
    }
}
pub fn xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\r', "&#13;")
        .replace('\n', "&#10;")
        .replace('\t', "&#9;")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(args: &str) -> Result<Options> {
        Options::parse(args.split_whitespace().map(OsString::from))
    }
    #[test]
    fn fail_closed_on_malformed_scope() {
        for s in [
            "--windows",
            "--windows 0",
            "--windows 1,,2",
            "--windows 3,x",
            "--windows 1 --windows 2",
            "--windos 1",
            "--frontmost --most-tabs",
            "--report --windows 2",
            "--inspect a --report b",
        ] {
            assert!(parse(s).is_err(), "{s}");
        }
    }
    #[test]
    fn normal_and_scoped_order() {
        assert!(!parse("").unwrap().frontmost);
        assert!(parse("--frontmost").unwrap().frontmost);
        let opts = parse("--windows 3,1,3").unwrap();
        assert!(opts.frontmost);
        assert_eq!(opts.windows.unwrap().len(), 2);
        assert!(!parse("--windows 3,1 --most-tabs").unwrap().frontmost);
    }
    #[test]
    fn protects_xml_attributes() {
        assert_eq!(
            xml("資料 & \"<x>\"\n"),
            "資料 &amp; &quot;&lt;x&gt;&quot;&#10;"
        );
    }
}

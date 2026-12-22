// SPDX-License-Identifier: GPL-3.0-or-later
//! Command line options.

const SCREENSHOT_SCRIPT: &str = "qrc:/qt/qml/io/github/squigeffects/qml/Screenshot.qml";

pub const HELP: &str = "\
Squig Effects: EQ headphones from squig.link in EasyEffects

Usage: squig-effects [LINK]

  LINK           a squig.link address to open, with or without a ?share= part
  -h, --help     show this text
  -V, --version  show the version
";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub help: bool,
    pub version: bool,
    /// A squig.link address to open.
    pub link: Option<String>,
    /// Page and file name. Shows made-up data and never uses the network.
    pub screenshot: Option<(String, String)>,
    /// QML file that drives the window, for development.
    pub script: String,
    /// Use made-up data and neither the network nor EasyEffects.
    pub sample: bool,
    /// Use EasyEffects and the usual folders even with made-up data. For checks in the sandbox.
    pub easyeffects: bool,
    /// Size of the window instead of the saved one.
    pub size: Option<(u32, u32)>,
    pub unknown: Option<String>,
}

impl Options {
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Self {
        let mut options = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "-h" | "--help" => options.help = true,
                "-V" | "--version" => options.version = true,
                "--screenshot" => {
                    options.screenshot = args.next().zip(args.next());
                    options.script = SCREENSHOT_SCRIPT.to_owned();
                    options.sample = true;
                }
                "--size" => {
                    options.size = args.next().and_then(|size| {
                        let (width, height) = size.split_once('x')?;
                        width.parse().ok().zip(height.parse().ok())
                    });
                }
                "--sample" => options.sample = true,
                "--easyeffects" => options.easyeffects = true,
                "--script" => options.script = args.next().unwrap_or_default(),
                link if link.starts_with("http://") || link.starts_with("https://") => {
                    options.link = Some(arg);
                }
                _ => options.unknown = Some(arg),
            }
        }
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &str) -> Options {
        Options::from_args(args.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn reads_options() {
        assert_eq!(parse(""), Options::default());
        assert!(parse("--help").help);
        assert!(parse("-V").version);
        assert_eq!(
            parse("https://x.squig.link/").link.unwrap(),
            "https://x.squig.link/"
        );
        assert_eq!(parse("--wat").unknown.unwrap(), "--wat");
        let shot = parse("--screenshot browse /tmp/a.png");
        assert_eq!(
            shot.screenshot.unwrap(),
            ("browse".into(), "/tmp/a.png".into())
        );
        assert_eq!(shot.script, SCREENSHOT_SCRIPT);
        assert_eq!(parse("--size 800x560").size, Some((800, 560)));
        assert!(shot.sample && !parse("--script a.qml").sample);
    }
}

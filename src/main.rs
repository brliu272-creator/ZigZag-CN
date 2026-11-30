use anyhow::{Context, Result, bail};
use clap::{
    Command, CommandFactory, FromArgMatches, Parser, Subcommand, builder::PossibleValuesParser,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Instant;
use zigzag::checks::{self, Level};
use zigzag::design::Design;
use zigzag::document::Document;
use zigzag::formats::preview;
use zigzag::params::FABRICS;

mod cli_i18n;
use cli_i18n::{language as cli_language, set as cli_set, tr as cli_tr};

#[derive(Parser)]
#[command(
    name = "zigzag",
    version,
    about = "SVG → embroidery (PES, DST, Brother Skitch)"
)]
struct Cli {
    #[arg(long, global = true, value_name = "LANG", value_parser = ["en", "zh_Hans"], default_value = "en")]
    lang: String,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Convert an SVG (or a PNG, JPEG, WebP, GIF, BMP or TIFF logo, traced first). Output format comes from each file extension:
    /// .pes .dst .exp .jef .vp3 .pec .pen (Skitch stream), .svg or .png (stitch preview), .html (worksheet).
    Convert {
        input: PathBuf,
        #[arg(short, long = "out", required = true)]
        out: Vec<PathBuf>,
        /// The hoop for previews and checks, in mm: WIDTHxHEIGHT (130x180)
        /// or one number for a square. Default: the hoop saved in the file
        /// (100 × 100 if none).
        #[arg(long, value_parser = parse_hoop)]
        hoop: Option<(f64, f64)>,
        /// Beside each machine file, write FILE.objects.json: which object
        /// each stitch, jump and trim in it is for.
        #[arg(long)]
        objects: bool,
        /// Place another file in the design, as File › Place does: a
        /// machine file (PES, PEC, DST, EXP, JEF or VP3) at the size it was
        /// digitized, or an SVG or image. Centered in the hoop, or FILE@X,Y
        /// for a center X mm right of and Y mm below the hoop's. Repeat for
        /// more; each is sewn after the ones before.
        #[arg(long, value_name = "FILE[@X,Y]", value_parser = parse_place)]
        place: Vec<(PathBuf, Option<(f64, f64)>)>,
        #[command(flatten)]
        settings: SettingsArgs,
    },
    /// Print stitch statistics and design checks for an SVG.
    Info {
        input: PathBuf,
        #[command(flatten)]
        settings: SettingsArgs,
    },
    /// List fabric presets.
    Fabrics,
    /// List the machines a design can be set up for (`--machine`).
    Machines,
    /// List the Skitch conversation in a Bluetooth recording of Artspira
    /// (iPhone PacketLogger .pklg, or Android btsnoop_hci.log), to work out
    /// undocumented commands such as the machine settings.
    Capture {
        file: PathBuf,
        /// Also the upload's data chunks and the status polling.
        #[arg(long)]
        all: bool,
        /// Every ATT write, read and notification, not just the Skitch's.
        #[arg(long)]
        raw: bool,
    },
    /// Send to a Brother or Baby Lock machine with Wireless LAN (as Brother's
    /// Design Database Transfer does), over this computer's network.
    Wlan {
        #[command(subcommand)]
        cmd: WlanCmd,
    },
    /// Send to a USB stick, or a machine plugged in by its USB cable that
    /// shows up as a drive.
    Usb {
        #[command(subcommand)]
        cmd: UsbCmd,
    },
    /// Talk to a Brother Skitch (PP1) over Bluetooth.
    Skitch {
        #[command(subcommand)]
        cmd: SkitchCmd,
        /// Only connect to a machine whose Bluetooth name contains this.
        #[arg(long, global = true)]
        name: Option<String>,
        /// Seconds to scan for the machine.
        #[arg(long, global = true, default_value_t = 10)]
        scan: u64,
    },
}

/// Override settings saved in the file.
#[derive(clap::Args)]
struct SettingsArgs {
    /// Fabric preset (see `zigzag fabrics`).
    #[arg(long)]
    fabric: Option<String>,
    /// The machine the design is for (see `zigzag machines`): the design
    /// goes in the machine's default hoop unless it's already in one of
    /// its hoops.
    #[arg(long)]
    machine: Option<String>,
    /// No stitch shorter than this, mm (0.1 to 1): for machines that drop
    /// short stitches. Default: what the file or the machine says.
    #[arg(long, value_name = "MM")]
    min_stitch: Option<f64>,
    /// Lock stitches: none, or STYLE:MM:COUNT with style back or triangle
    /// (back:0.4:4 is the usual). Default: what the file or the machine says.
    #[arg(long, value_name = "LOCK")]
    lock: Option<String>,
    /// Warn about satins narrower than this on average, mm (0 to 3; 0
    /// never warns). Default: what the file says, or 1.
    #[arg(long, value_name = "MM")]
    narrow_satin: Option<f64>,
    /// Cap sewing order: center-out, bottom-up.
    #[arg(long)]
    hat: bool,
    /// Where the thread can't get from one part of an object to the next
    /// out of sight, sew it over the fill already there instead of
    /// cutting it: fewer cuts, and running stitch on top of the fill.
    #[arg(long)]
    over_sewn: bool,
    /// Keep fill stitches underneath overlapping objects.
    #[arg(long)]
    keep_overlaps: bool,
    /// Stitch settings for every object that doesn't set its own, written
    /// as in layer names: pc=0.3 (pull compensation, mm per side),
    /// ul=center (satin underlay), s=0.4 (spacing), l=2.5 (stitch length),
    /// lean=8, even=0, split=6, u=0 and the rest. Several in one quoted
    /// value, or the option again: --set "pc=0.3 ul=center".
    #[arg(long = "set", value_name = "SETTINGS")]
    set: Vec<String>,
}

impl SettingsArgs {
    fn open(&self, input: &Path) -> Result<Document> {
        let mut doc =
            Document::open(input).with_context(|| t!("opening {file}", file = input.display()))?;
        if let Some(f) = &self.fabric {
            if zigzag::params::Fabric::by_id(f).is_none() {
                bail!(
                    "{}",
                    t!(
                        "unknown fabric '{fabric}' (see `zigzag fabrics`)",
                        fabric = f
                    )
                );
            }
            doc.settings.fabric = f.clone();
        }
        if let Some(m) = &self.machine {
            let Some(p) = zigzag::machine::profile::builtin_named(m) else {
                bail!(
                    "{}",
                    t!(
                        "unknown machine '{machine}' (see `zigzag machines`)",
                        machine = m
                    )
                );
            };
            p.apply(&mut doc.settings, true);
        }
        if let Some(m) = self.min_stitch {
            if !zigzag::document::MIN_STITCH_MM.contains(&m) {
                bail!("{}", t!("--min-stitch must be from 0.1 to 1 (mm)"));
            }
            doc.settings.min_stitch_mm = m;
        }
        if let Some(l) = &self.lock {
            let Some(lock) = zigzag::formats::Lock::parse(l) else {
                bail!(
                    "{}",
                    t!(
                        "--lock must be none, back, triangle, or STYLE:MM:COUNT (e.g. triangle:0.5:3)"
                    )
                );
            };
            doc.settings.lock = lock;
        }
        if let Some(m) = self.narrow_satin {
            if !zigzag::document::NARROW_SATIN_MM.contains(&m) {
                bail!("{}", t!("--narrow-satin must be from 0 to 3 (mm)"));
            }
            doc.settings.narrow_satin_mm = m;
        }
        if self.hat {
            doc.settings.hat_order = true;
        }
        if self.over_sewn {
            doc.settings.over_sewn = true;
        }
        if self.keep_overlaps {
            doc.settings.remove_overlaps = false;
        }
        if !self.set.is_empty() {
            let all = self.set.join(" ");
            for tok in all.split([' ', ',', ';']).filter(|t| !t.is_empty()) {
                if zigzag::params::Params::parse(tok) == zigzag::params::Params::default() {
                    bail!(
                        "{}",
                        t!(
                            "--set: '{token}' isn't a stitch setting (e.g. pc=0.3, ul=center, s=0.4, lean=8)",
                            token = tok
                        )
                    );
                }
            }
            // Under every object's own settings, like a layer they're all in.
            let base = zigzag::params::Params::parse(&all);
            for shape in &mut doc.shapes {
                shape.params = base.merged(&shape.params);
            }
        }
        Ok(doc)
    }
}

#[derive(Subcommand)]
enum UsbCmd {
    /// List the USB drives plugged in.
    List,
    /// Write a design to the top of a drive: an SVG, sewn in the format
    /// its machine reads (or --format), or a machine file as it is. An EXP
    /// gets BERNINA's .inf thread colors beside it.
    Send {
        input: PathBuf,
        /// The drive: its name or where it's mounted. Without it, the one
        /// drive plugged in.
        #[arg(long)]
        to: Option<String>,
        /// The machine file to write (pes, dst, exp, jef, vp3, pec). For an
        /// SVG without it: the format of the machine it's set up for, else
        /// PES.
        #[arg(long)]
        format: Option<String>,
        /// Eject the drive afterwards.
        #[arg(long)]
        eject: bool,
    },
}

#[derive(Subcommand)]
enum WlanCmd {
    /// Search this computer's network for machines that take designs.
    Find,
    /// What a machine says about itself, and its memory.
    Info {
        /// The machine's address (it shows it in Settings, Wireless LAN › Others).
        host: String,
    },
    /// Send a design: an SVG (sewn as PES with its saved settings) or a
    /// .pes, .dst, .phc, .phx or .pen file as it is.
    Send {
        input: PathBuf,
        /// The machine's address. Without it, the one machine found on the
        /// network.
        #[arg(long)]
        to: Option<String>,
    },
}

#[derive(Subcommand)]
enum SkitchCmd {
    /// Show machine model, firmware, hoop size and status.
    Info,
    /// Show status and sewing progress.
    Status,
    /// Read the machine's settings bytes; with --log, add them to a file and
    /// show which bytes changed since the last line in it.
    Settings {
        /// What you changed in Artspira since the last read.
        #[arg(long, default_value = "")]
        label: String,
        #[arg(long)]
        log: Option<PathBuf>,
    },
    /// Convert an SVG and upload it.
    Send {
        input: PathBuf,
        /// Trace the design outline after upload.
        #[arg(long)]
        trace: bool,
        /// Start sewing after upload (and trace).
        #[arg(long)]
        sew: bool,
    },
}

/// English keys for the text derive(clap) puts in the command tree. Keeping
/// these here makes every CLI msgid a literal `cli_tr!` / `t!` reference that
/// tools/check_cli_i18n.py can check against the independent catalog.
fn command_about(id: &str) -> Option<&'static str> {
    Some(match id {
        "zigzag" => "SVG → embroidery (PES, DST, Brother Skitch)",
        "convert" => {
            "Convert an SVG (or a PNG, JPEG, WebP, GIF, BMP or TIFF logo, traced first). Output format comes from each file extension:"
        }
        "info" => "Print stitch statistics and design checks for an SVG.",
        "fabrics" => "List fabric presets.",
        "machines" => "List the machines a design can be set up for (`--machine`).",
        "capture" => {
            "List the Skitch conversation in a Bluetooth recording of Artspira (iPhone PacketLogger .pklg, or Android btsnoop_hci.log), to work out undocumented commands such as the machine settings."
        }
        "wlan" => {
            "Send to a Brother or Baby Lock machine with Wireless LAN (as Brother's Design Database Transfer does), over this computer's network."
        }
        "usb" => {
            "Send to a USB stick, or a machine plugged in by its USB cable that shows up as a drive."
        }
        "skitch" => "Talk to a Brother Skitch (PP1) over Bluetooth.",
        "list" => "List the USB drives plugged in.",
        "find" => "Search this computer's network for machines that take designs.",
        "status" => "Show status and sewing progress.",
        "settings" => {
            "Read the machine's settings bytes; with --log, add them to a file and show which bytes changed since the last line in it."
        }
        "help" => "Print this message or the help of the given subcommand(s)",
        _ => return None,
    })
}

// `send` and `info` occur under more than one parent. Their parent-specific
// short descriptions are selected in `command_about_for`, below.
fn command_about_for(id: &str, parent: Option<&str>) -> Option<&'static str> {
    match (parent, id) {
        (Some("usb"), "send") => Some(
            "Write a design to the top of a drive: an SVG, sewn in the format its machine reads (or --format), or a machine file as it is. An EXP gets BERNINA's .inf thread colors beside it.",
        ),
        (Some("wlan"), "send") => Some(
            "Send a design: an SVG (sewn as PES with its saved settings) or a .pes, .dst, .phc, .phx or .pen file as it is.",
        ),
        (Some("usb" | "wlan" | "skitch"), "info") => Some(match parent.unwrap() {
            "wlan" => "What a machine says about itself, and its memory.",
            _ => "Show machine model, firmware, hoop size and status.",
        }),
        _ => command_about(id),
    }
}

fn command_long_about(id: &str, parent: Option<&str>) -> Option<&'static str> {
    match (parent, id) {
        (Some("zigzag"), "convert") => Some(
            "Convert an SVG (or a PNG, JPEG, WebP, GIF, BMP or TIFF logo, traced first). Output format comes from each file extension:\n.pes .dst .exp .jef .vp3 .pec .pen (Skitch stream), .svg or .png (stitch preview), .html (worksheet).",
        ),
        (Some("zigzag"), "capture") => Some(
            "List the Skitch conversation in a Bluetooth recording of Artspira (iPhone PacketLogger .pklg, or Android btsnoop_hci.log), to work out undocumented commands such as the machine settings.",
        ),
        (Some("zigzag"), "wlan") => Some(
            "Send to a Brother or Baby Lock machine with Wireless LAN (as Brother's Design Database Transfer does), over this computer's network.",
        ),
        (Some("zigzag"), "usb") => Some(
            "Send to a USB stick, or a machine plugged in by its USB cable that shows up as a drive.",
        ),
        (Some("usb"), "send") => Some(
            "Write a design to the top of a drive: an SVG, sewn in the format its machine reads (or --format), or a machine file as it is. An EXP gets BERNINA's .inf thread colors beside it.",
        ),
        (Some("wlan"), "send") => Some(
            "Send a design: an SVG (sewn as PES with its saved settings) or a .pes, .dst, .phc, .phx or .pen file as it is.",
        ),
        _ => None,
    }
}

fn arg_help(id: &str) -> Option<&'static str> {
    Some(match id {
        "lang" => "Interface language (en or zh_Hans; defaults to ZIGZAG_LANG or English)",
        "hoop" => {
            "The hoop for previews and checks, in mm: WIDTHxHEIGHT (130x180) or one number for a square. Default: the hoop saved in the file (100 × 100 if none)."
        }
        "objects" => {
            "Beside each machine file, write FILE.objects.json: which object each stitch, jump and trim in it is for."
        }
        "place" => {
            "Place another file in the design, as File › Place does: a machine file (PES, PEC, DST, EXP, JEF or VP3) at the size it was digitized, or an SVG or image. Centered in the hoop, or FILE@X,Y for a center X mm right of and Y mm below the hoop's. Repeat for more; each is sewn after the ones before."
        }
        "fabric" => "Fabric preset (see `zigzag fabrics`).",
        "machine" => {
            "The machine the design is for (see `zigzag machines`): the design goes in the machine's default hoop unless it's already in one of its hoops."
        }
        "min_stitch" => {
            "No stitch shorter than this, mm (0.1 to 1): for machines that drop short stitches. Default: what the file or the machine says."
        }
        "lock" => {
            "Lock stitches: none, or STYLE:MM:COUNT with style back or triangle (back:0.4:4 is the usual). Default: what the file or the machine says."
        }
        "narrow_satin" => {
            "Warn about satins narrower than this on average, mm (0 to 3; 0 never warns). Default: what the file says, or 1."
        }
        "hat" => "Cap sewing order: center-out, bottom-up.",
        "over_sewn" => {
            "Where the thread can't get from one part of an object to the next out of sight, sew it over the fill already there instead of cutting it: fewer cuts, and running stitch on top of the fill."
        }
        "keep_overlaps" => "Keep fill stitches underneath overlapping objects.",
        "set" => {
            "Stitch settings for every object that doesn't set its own, written as in layer names: pc=0.3 (pull compensation, mm per side), ul=center (satin underlay), s=0.4 (spacing), l=2.5 (stitch length), lean=8, even=0, split=6, u=0 and the rest. Several in one quoted value, or the option again: --set \"pc=0.3 ul=center\"."
        }
        "all" => "Also the upload's data chunks and the status polling.",
        "raw" => "Every ATT write, read and notification, not just the Skitch's.",
        "to" => "The drive: its name or where it's mounted. Without it, the one drive plugged in.",
        "format" => {
            "The machine file to write (pes, dst, exp, jef, vp3, pec). For an SVG without it: the format of the machine it's set up for, else PES."
        }
        "eject" => "Eject the drive afterwards.",
        "host" => "The machine's address (it shows it in Settings, Wireless LAN › Others).",
        "name" => "Only connect to a machine whose Bluetooth name contains this.",
        "scan" => "Seconds to scan for the machine.",
        "label" => "What you changed in Artspira since the last read.",
        "trace" => "Trace the design outline after upload.",
        "sew" => "Start sewing after upload (and trace).",
        "help" => "Print help",
        "version" => "Print version",
        "subcommand" => "Print help for the subcommand(s)",
        _ => return None,
    })
}

fn arg_long_help(id: &str) -> Option<&'static str> {
    Some(match id {
        "help" => "Print help (see a summary with '-h')",
        _ => return arg_help(id),
    })
}

fn arg_help_for(id: &str, parent: Option<&str>) -> Option<&'static str> {
    match (parent, id) {
        (Some("wlan"), "to") => {
            Some("The machine's address. Without it, the one machine found on the network.")
        }
        (Some("help"), "subcommand") => Some("Print help for the subcommand(s)"),
        _ => arg_help(id),
    }
}

const HELP_TEMPLATE: &str =
    "{before-help}{about-with-newline}\n{usage-heading} {usage}\n\n{all-args}{after-help}";

/// Clap hard-codes the labels for default and possible values as English too.
/// Hide only their help rendering and append the same information translated;
/// the argument parsers and their defaults remain untouched.
fn localized_arg_spec(arg: &clap::Arg) -> String {
    let defaults: Vec<String> = arg
        .get_default_values()
        .iter()
        .map(|value| value.to_string_lossy().into_owned())
        .collect();
    let possible: Vec<String> = arg
        .get_possible_values()
        .iter()
        .map(|value| value.get_name().to_owned())
        .collect();
    let mut suffix = String::new();
    if !defaults.is_empty() {
        suffix.push(' ');
        suffix.push_str(&t!("[default: {values}]", values = defaults.join(" ")));
    }
    if !possible.is_empty() {
        suffix.push(' ');
        suffix.push_str(&t!(
            "[possible values: {values}]",
            values = possible.join(", ")
        ));
    }
    suffix
}

/// Localize every level of the built command, including clap's generated
/// `help`, `help <command>` and `--version` arguments. Calling `build` first
/// materializes those generated nodes; changing help never changes an arg's
/// id, action, parser, cardinality or global propagation.
fn localize_command(command: Command) -> Command {
    fn visit(mut command: Command, parent: Option<&str>, chinese: bool) -> Command {
        let id = command.get_name().to_owned();
        if let Some(text) = command_about_for(&id, parent) {
            command = command.about(cli_tr(text));
        }
        if chinese {
            if let Some(text) = command_long_about(&id, parent) {
                command = command.long_about(cli_tr(text));
            }
        }
        command = command.mut_subcommands(|sub| visit(sub, Some(&id), chinese));
        command = command.mut_args(|arg| {
            let mut arg = arg;
            let id = arg.get_id().as_str().to_owned();
            if !chinese && matches!(id.as_str(), "help" | "version" | "subcommand") {
                // Clap varies the built-in --help wording depending on
                // whether long help exists. Leave its English text alone.
                return arg;
            }
            let spec_suffix = if chinese {
                localized_arg_spec(&arg)
            } else {
                String::new()
            };
            if let Some(text) = arg_help_for(&id, parent) {
                let text = if id == "help" && arg.get_long_help().is_some() {
                    cli_tr("Print help (see more with '--help')")
                } else {
                    cli_tr(text)
                };
                arg = arg.help(format!("{text}{spec_suffix}"));
            }
            if chinese {
                if let Some(text) = arg_long_help(&id) {
                    // The `to` option has different help under wlan and usb.
                    let text = if id == "to" {
                        arg_help_for(&id, parent).unwrap_or(text)
                    } else {
                        text
                    };
                    arg = arg.long_help(format!("{}{spec_suffix}", cli_tr(text)));
                }
                if !spec_suffix.is_empty() {
                    arg = arg.hide_default_value(true).hide_possible_values(true);
                }
            }
            if chinese {
                // Clap hard-codes Arguments/Options in `{all-args}`. Giving
                // each arg a localized heading moves it to Clap's custom
                // heading path, retaining its native layout and wrapping.
                let heading = if arg.is_positional() {
                    cli_tr("Arguments")
                } else {
                    cli_tr("Options")
                };
                arg = arg.help_heading(heading);
            }
            arg
        });
        if chinese {
            // `{usage}` is otherwise rendered by Clap with English category
            // markers. An override changes help/error wording only, not any
            // argument or subcommand definition.
            let usage = command.render_usage().to_string();
            let usage = usage.strip_prefix("Usage: ").unwrap_or(&usage);
            let usage = usage
                .replace("[OPTIONS]", cli_tr("[OPTIONS]"))
                .replace("<COMMAND>", cli_tr("<COMMAND>"));
            command = command
                .override_usage(usage)
                .help_template(cli_tr(HELP_TEMPLATE))
                .subcommand_help_heading(cli_tr("Commands"));
        } else {
            // This is Clap's own default template, literally. Keeping it
            // explicit makes the English layout independent of Clap's
            // no-arguments special case and of the Chinese custom headings.
            command = command.help_template(cli_tr(HELP_TEMPLATE));
        }
        command
    }
    visit(command, None, cli_language() == "zh_Hans")
}

fn command_for(language: &'static str) -> Command {
    let mut command = Cli::command();
    command = command.mut_args(|arg| {
        if arg.get_id().as_str() == "lang" {
            // The pre-scan has already validated this value. Clap still owns
            // validation and duplicate/missing-value errors during parsing.
            arg.default_value(language)
                .value_parser(PossibleValuesParser::new(["en", "zh_Hans"]))
        } else {
            arg
        }
    });
    command.build();
    localize_command(command)
}

/// Look only for the global language option before asking Clap to parse.
/// Everything after `--` is positional and is intentionally left alone.
fn requested_language(args: &[OsString]) -> Result<&'static str> {
    let valid = |code: &str| match code {
        "en" => Some("en"),
        "zh_Hans" => Some("zh_Hans"),
        _ => None,
    };
    // The environment is only a default. An unsupported or non-Unicode
    // environment value falls back to English. Keep the last valid selection
    // so an invalid later value can itself be reported in that language.
    let mut selected = std::env::var("ZIGZAG_LANG")
        .ok()
        .and_then(|code| valid(&code))
        .unwrap_or("en");
    let mut explicit = None;
    let mut i = 1;
    while i < args.len() {
        let arg = args[i].to_string_lossy();
        if arg == "--" {
            break;
        }
        if arg == "--lang" {
            if let Some(value) = args.get(i + 1) {
                let code = value.to_string_lossy();
                let Some(code) = valid(&code) else {
                    cli_set(selected);
                    return Err(anyhow::anyhow!(t!(
                        "invalid value '{code}' for '--lang <LANG>': expected en or zh_Hans",
                        code = code
                    )));
                };
                explicit = Some(code);
                selected = code;
                i += 2;
                continue;
            }
        } else if let Some(code) = arg.strip_prefix("--lang=") {
            let Some(code) = valid(code) else {
                cli_set(selected);
                return Err(anyhow::anyhow!(t!(
                    "invalid value '{code}' for '--lang <LANG>': expected en or zh_Hans",
                    code = code
                )));
            };
            explicit = Some(code);
            selected = code;
        }
        i += 1;
    }
    Ok(explicit.unwrap_or(selected))
}

fn print_clap_error(error: clap::Error) -> ! {
    if cli_language() != "zh_Hans"
        || matches!(
            error.kind(),
            clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
        )
    {
        error.exit();
    }
    let raw = error.to_string();
    let mut lines = Vec::new();
    for line in raw.lines() {
        if line == "error: the following required arguments were not provided:" {
            lines.push(t!("error: the following required arguments were not provided:").to_owned());
        } else if let Some(rest) = line.strip_prefix("error: unexpected argument '") {
            if let Some(arg) = rest.strip_suffix("' found") {
                lines.push(t!("error: unexpected argument '{arg}' found", arg = arg));
            } else {
                lines.push(line.to_owned());
            }
        } else if let Some(rest) = line.trim_start().strip_prefix("tip: to pass '") {
            if let Some((arg, _)) = rest.split_once("' as a value, use '-- ") {
                lines.push(format!(
                    "  {}",
                    t!("tip: to pass '{arg}' as a value, use '-- {arg}'", arg = arg)
                ));
            } else {
                lines.push(line.to_owned());
            }
        } else if let Some(rest) = line.strip_prefix("error: invalid value '") {
            if let Some((value, rest)) = rest.split_once("' for '")
                && let Some((arg, reason)) = rest.split_once("': ")
            {
                lines.push(t!(
                    "error: invalid value '{value}' for '{arg}': {reason}",
                    value = value,
                    arg = arg,
                    reason = reason
                ));
            } else {
                lines.push(line.to_owned());
            }
        } else if let Some(rest) = line.strip_prefix("error: unrecognized subcommand '") {
            if let Some(name) = rest.strip_suffix('\'') {
                lines.push(t!("error: unrecognized subcommand '{name}'", name = name));
            } else {
                lines.push(line.to_owned());
            }
        } else if let Some(rest) = line.strip_prefix("error: a value is required for '") {
            if let Some(arg) = rest.strip_suffix("' but none was supplied") {
                lines.push(t!(
                    "error: a value is required for '{arg}' but none was supplied",
                    arg = arg
                ));
            } else {
                lines.push(line.to_owned());
            }
        } else if let Some(usage) = line.strip_prefix("Usage: ") {
            lines.push(format!("{} {usage}", cli_tr("Usage:")));
        } else if line == "For more information, try '--help'." {
            lines.push(t!("For more information, try '--help'.").to_owned());
        } else {
            lines.push(line.to_owned());
        }
    }
    eprintln!("{}", lines.join("\n"));
    std::process::exit(error.exit_code())
}

fn main() -> Result<()> {
    let args: Vec<OsString> = std::env::args_os().collect();
    let language = requested_language(&args)?;
    cli_set(language);
    let matches = match command_for(language).try_get_matches_from(args) {
        Ok(matches) => matches,
        Err(error) => print_clap_error(error),
    };
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|error| error.exit());
    let _ = cli.lang; // Parsed (and propagated) by Clap; never machine output.
    match cli.cmd {
        Cmd::Convert {
            input,
            out,
            hoop,
            objects,
            place,
            settings,
        } => {
            let t0 = Instant::now();
            let mut doc = settings
                .open(&input)
                .with_context(|| t!("opening {file}", file = input.display()))?;
            for (file, at) in &place {
                let at = zigzag::document::Placement {
                    center_mm: *at,
                    ..Default::default()
                };
                let added = doc
                    .place_file(file, at)
                    .with_context(|| t!("placing {file}", file = file.display()))?;
                eprintln!(
                    "{}",
                    t!(
                        "placed {file} ({n} objects)",
                        file = file.display(),
                        n = added.len()
                    )
                );
            }
            let hoop = hoop.unwrap_or(doc.settings.hoop);
            let t_load = t0.elapsed();
            let d = doc.plan();
            let t_plan = t0.elapsed() - t_load;
            for path in &out {
                write_output(&doc, &d, path, hoop)
                    .with_context(|| t!("writing {file}", file = path.display()))?;
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                if objects && let Some(map) = doc.object_map(&d, ext, &file) {
                    let to = Document::object_map_path(path);
                    std::fs::write(&to, serde_json::to_string_pretty(&map)?)
                        .with_context(|| t!("writing {file}", file = to.display()))?;
                    eprintln!("{}", t!("wrote {path}", path = to.display()));
                }
            }
            summary(&d);
            print_checks(&doc, &d, hoop);
            eprintln!(
                "{}",
                t!(
                    "loaded in {load} ms, planned in {plan} ms, total {total} ms",
                    load = format!("{:.1}", ms(t_load)),
                    plan = format!("{:.1}", ms(t_plan)),
                    total = format!("{:.1}", ms(t0.elapsed()))
                )
            );
        }
        Cmd::Info { input, settings } => {
            let doc = settings
                .open(&input)
                .with_context(|| t!("opening {file}", file = input.display()))?;
            let d = doc.plan();
            eprintln!(
                "{}",
                t!(
                    "fabric: {fabric}{hat}{overlaps}{note}",
                    fabric = fabric_name(doc.settings.fabric().id),
                    hat = if doc.settings.hat_order {
                        t!(", cap order")
                    } else {
                        ""
                    },
                    overlaps = if doc.settings.remove_overlaps {
                        ""
                    } else {
                        t!(", overlaps kept")
                    },
                    note = settings_note(&doc.settings)
                )
            );
            summary(&d);
            print_checks(&doc, &d, doc.settings.hoop);
        }
        Cmd::Fabrics => {
            for f in FABRICS {
                println!(
                    "{:<15} {}\n{:<15} {}",
                    f.id,
                    fabric_name(f.id),
                    "",
                    fabric_about(f.id)
                );
            }
        }
        Cmd::Machines => {
            for p in zigzag::machine::profile::builtin() {
                println!("{}", machine_lines(p));
            }
        }
        Cmd::Skitch { cmd, name, scan } => skitch(cmd, name, scan)?,
        Cmd::Wlan { cmd } => wlan(cmd)?,
        Cmd::Usb { cmd } => usb(cmd)?,
        Cmd::Capture { file, all, raw } => {
            use zigzag::machine::capture;
            let bytes = std::fs::read(&file)
                .with_context(|| t!("reading {file}", file = file.display()))?;
            let atts = capture::read_att(&bytes).with_context(|| {
                t!(
                    "reading Bluetooth traffic from {file}",
                    file = file.display()
                )
            })?;
            if raw {
                for a in &atts {
                    println!(
                        "{:9.3}  {:?} op 0x{:02x} handle 0x{:04x}  {}",
                        a.t,
                        a.dir,
                        a.op,
                        a.handle,
                        capture::hex(&a.value, &[])
                    );
                }
            } else {
                let msgs = capture::skitch_messages(&atts);
                if msgs.is_empty() {
                    bail!(
                        "{}",
                        t!(
                            "no Skitch traffic found in {file} ({n} ATT operations); try --raw",
                            file = file.display(),
                            n = atts.len()
                        )
                    );
                }
                print!(
                    "{}",
                    localize_capture_listing(&capture::listing(&msgs, all))
                );
            }
        }
    }
    Ok(())
}

fn ms(d: std::time::Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn fabric_name(id: &str) -> String {
    match id {
        "standard" => cli_tr("Standard (twill, denim, patches)").to_string(),
        "thin-cap" => cli_tr("Thin cotton cap (unstructured)").to_string(),
        "structured-cap" => cli_tr("Structured cap (buckram front)").to_string(),
        "knit" => cli_tr("Knit (beanie, jersey, fleece)").to_string(),
        _ => id.to_string(),
    }
}

fn fabric_about(id: &str) -> String {
    match id {
        "standard" => cli_tr("Stable woven fabric. Classic densities.").to_string(),
        "thin-cap" => cli_tr("Light, flexible crown. Lighter fill, more pull compensation, edge walk to keep shapes flat.").to_string(),
        "structured-cap" => cli_tr("Stiff front panel. Medium density.").to_string(),
        "knit" => cli_tr("Stretchy or lofty. Strong underlay (a center walk under satins from 1 mm) and pull compensation so stitches don't sink.").to_string(),
        _ => id.to_string(),
    }
}

/// `capture::listing` owns the protocol dump. Keep command names, bytes,
/// arrows and columns intact, translating only its human-readable suffix.
fn localize_capture_listing(listing: &str) -> String {
    let mut out = String::with_capacity(listing.len());
    for line in listing.lines() {
        out.push_str(line);
        if let Some((_, suffix)) = line.rsplit_once(" … (")
            && let Some(n) = suffix.strip_suffix(" bytes)")
            && let Ok(n) = n.parse::<usize>()
        {
            out.push_str(" … ");
            out.push_str(&t!("({n} bytes)", n = n));
            out.push('\n');
            continue;
        }
        out.push('\n');
    }
    // `str::lines` drops the final newline of an empty or non-newline-ended
    // string. Preserve it exactly, including the usual newline-ended dump.
    if !listing.ends_with('\n') && out.ends_with('\n') {
        out.pop();
    }
    out
}

fn count_prefix<'a>(text: &'a str, one: &str, many: &str) -> Option<(usize, bool, &'a str)> {
    let (n, rest) = text.split_once(' ')?;
    let n = n.parse().ok()?;
    if let Some(rest) = rest.strip_prefix(&format!("{one} ")) {
        Some((n, true, rest))
    } else {
        rest.strip_prefix(&format!("{many} "))
            .map(|rest| (n, false, rest))
    }
}

fn number_prefix(text: &str) -> Option<(&str, &str)> {
    let end = text
        .char_indices()
        .take_while(|(_, c)| c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))
        .last()
        .map_or(0, |(i, c)| i + c.len_utf8());
    (end > 0).then_some((&text[..end], &text[end..]))
}

fn cli_reason_text(reason: &str) -> String {
    match reason {
        "has more than one hole, so it can't be a single satin column" => {
            cli_tr("has more than one hole, so it can't be a single satin column").to_string()
        }
        "branches or bends too much for an automatic satin; split it into simple strokes, or use Fill" => {
            cli_tr("branches or bends too much for an automatic satin; split it into simple strokes, or use Fill").to_string()
        }
        "unknown error" => cli_tr("unknown error").to_string(),
        _ => {
            if let Some(rest) = reason.strip_prefix("is ")
                && let Some((width, tail)) = number_prefix(rest)
                && tail == " mm wide in places; satin over ~10 mm snags. Use Fill"
            {
                return t!(
                    "is {width} mm wide in places; satin over ~10 mm snags. Use Fill",
                    width = width
                );
            }
            reason.to_string()
        }
    }
}

/// The checks live in the library and return finished English sentences.
/// Reassemble their known forms here, leaving values and object names alone.
/// An unfamiliar future library diagnostic still falls back to English rather
/// than being dropped or mistranslated.
fn cli_issue_text(message: &str) -> String {
    if cli_language() != "zh_Hans" {
        return message.to_string();
    }
    match message {
        "Design fits the hoop but isn't centered in it." => {
            return cli_tr("Design fits the hoop but isn't centered in it.").to_string();
        }
        "Completely covered by objects sewn on top; it won't be stitched." => {
            return cli_tr("Completely covered by objects sewn on top; it won't be stitched.")
                .to_string();
        }
        "Looks like small lettering (under 4 mm tall). Fill won't read at this size: use Satin and keep letters at least 5 mm tall." =>
        {
            return cli_tr("Looks like small lettering (under 4 mm tall). Fill won't read at this size: use Satin and keep letters at least 5 mm tall.").to_string();
        }
        "Has a gap under 1 mm wide; thread will close it up." => {
            return cli_tr("Has a gap under 1 mm wide; thread will close it up.").to_string();
        }
        "A motif fill with no motif is filled instead: draw one and use Use as Motif." => {
            return cli_tr(
                "A motif fill with no motif is filled instead: draw one and use Use as Motif.",
            )
            .to_string();
        }
        "Make the letters taller, or pick a font with heavier strokes." => {
            return cli_tr("Make the letters taller, or pick a font with heavier strokes.")
                .to_string();
        }
        "Make it larger, or sew its thin parts as Run objects of their own." => {
            return cli_tr("Make it larger, or sew its thin parts as Run objects of their own.")
                .to_string();
        }
        _ => {}
    }
    if let Some(rest) = message.strip_prefix("The thread crosses ")
        && let Some((rows, _tail)) = rest.split_once(" rows of stitches already sewn on its way from one part of this object to the next, and shows on top of them.")
        && let Ok(rows) = rows.parse::<usize>()
    {
        return t!("The thread crosses {rows} rows of stitches already sewn on its way from one part of this object to the next, and shows on top of them.", rows = rows);
    }
    if let Some(rest) = message.strip_prefix("Design is ")
        && let Some((width, rest)) = rest.split_once(" × ")
        && let Some((height, rest)) = rest.split_once(" mm; the hoop sews ")
        && let Some((hoop_width, rest)) = rest.split_once(" × ")
        && let Some((hoop_height, tail)) = rest.split_once(" mm.")
        && tail.is_empty()
    {
        return t!(
            "Design is {width} × {height} mm; the hoop sews {hoop_width} × {hoop_height} mm.",
            width = width,
            height = height,
            hoop_width = hoop_width,
            hoop_height = hoop_height
        );
    }
    if let Some(rest) = message.strip_prefix("Only ")
        && let Some((size, _tail)) =
            rest.split_once(" mm across: too small to fill. Make it bigger or use Run.")
    {
        return t!(
            "Only {size} mm across: too small to fill. Make it bigger or use Run.",
            size = size
        );
    }
    if let Some(rest) = message.strip_prefix("Only ")
        && let Some((size, _tail)) =
            rest.split_once(" mm wide: Satin looks cleaner than Fill on narrow shapes.")
    {
        return t!(
            "Only {size} mm wide: Satin looks cleaner than Fill on narrow shapes.",
            size = size
        );
    }
    if let Some(rest) = message.strip_prefix("Satin up to ")
        && let Some((max, rest)) = rest.split_once(" mm wide: stitches longer than ")
        && let Some((split, _tail)) = rest.split_once(" mm are split so they don't snag.")
    {
        return t!(
            "Satin up to {max} mm wide: stitches longer than {split} mm are split so they don't snag.",
            max = max,
            split = split
        );
    }
    if let Some(rest) = message.strip_prefix("Satin up to ")
        && let Some((max, _tail)) = rest.split_once(
            " mm wide: stitches over ~7 mm get loose and snag. Turn on auto split or use Fill.",
        )
    {
        return t!(
            "Satin up to {max} mm wide: stitches over ~7 mm get loose and snag. Turn on auto split or use Fill.",
            max = max
        );
    }
    if let Some(rest) = message.strip_prefix("Satin only ")
        && let Some((mean, _tail)) =
            rest.split_once(" mm wide on average: too narrow to look smooth. Use Run.")
    {
        return t!(
            "Satin only {mean} mm wide on average: too narrow to look smooth. Use Run.",
            mean = mean
        );
    }
    if let Some(rest) = message.strip_suffix(" it sews thin and ragged there.")
        && let Some((measure, advice)) = rest.split_once(" mm wide (thin strokes and points):")
        && let Some((percent, width)) = measure.split_once("% of this satin is under ")
    {
        let advice = if advice == " Make the letters taller, or pick a font with heavier strokes." {
            cli_tr("Make the letters taller, or pick a font with heavier strokes.")
        } else if advice == " Make it larger, or sew its thin parts as Run objects of their own." {
            cli_tr("Make it larger, or sew its thin parts as Run objects of their own.")
        } else {
            return message.to_string();
        };
        return t!(
            "{percent}% of this satin is under {width} mm wide (thin strokes and points): it sews thin and ragged there. {advice}",
            percent = percent,
            width = width,
            advice = advice
        );
    }
    if let Some((n, one, rest)) = count_prefix(message, "stitch", "stitches")
        && let Some(rest) = rest.strip_prefix("shorter than the shortest the document allows (")
        && let Some((limit, rest)) = rest.split_once(" mm; the shortest is ")
        && let Some((shortest, rest)) = rest.split_once(" mm, at ")
        && let Some((at, tail)) =
            rest.split_once("): a machine that drops short stitches would drop ")
        && tail.strip_suffix('.').is_some()
    {
        let pronoun = if one { cli_tr("it") } else { cli_tr("them") };
        return if one {
            t!(
                "1 stitch shorter than the shortest the document allows ({limit} mm; the shortest is {shortest} mm, at {at}): a machine that drops short stitches would drop {pronoun}.",
                limit = limit,
                shortest = shortest,
                at = at,
                pronoun = pronoun
            )
        } else {
            t!(
                "{n} stitches shorter than the shortest the document allows ({limit} mm; the shortest is {shortest} mm, at {at}): a machine that drops short stitches would drop {pronoun}.",
                n = n,
                limit = limit,
                shortest = shortest,
                at = at,
                pronoun = pronoun
            )
        };
    }
    if let Some((n, one, rest)) = count_prefix(message, "stitch", "stitches")
        && let Some(rest) = rest.strip_prefix("longer than ")
        && let Some((limit, rest)) = rest.split_once(" mm (the longest is ")
        && let Some((longest, rest)) = rest.split_once(" mm, at ")
        && let Some((at, _tail)) = rest.split_once("): more than a machine sews as one stitch. Shorten the stitch length, or turn on a satin's auto split.")
    {
        return if one {
            t!("1 stitch longer than {limit} mm (the longest is {longest} mm, at {at}): more than a machine sews as one stitch. Shorten the stitch length, or turn on a satin's auto split.", limit = limit, longest = longest, at = at)
        } else {
            t!("{n} stitches longer than {limit} mm (the longest is {longest} mm, at {at}): more than a machine sews as one stitch. Shorten the stitch length, or turn on a satin's auto split.", n = n, limit = limit, longest = longest, at = at)
        };
    }
    if let Some((n, one, rest)) = count_prefix(message, "piece", "pieces")
        && let Some(rest) = rest.strip_prefix("of thread between cuts with under ")
        && let Some((stitches, rest)) = rest.split_once(" stitches or ")
        && let Some((length, rest)) = rest.split_once(" mm of sewing (the shortest is ")
        && let Some((shortest, rest)) = rest.split_once(" mm, at ")
        && let Some((at, _tail)) = rest.split_once("): a trimmer can miss a piece that short. Join it to what's beside it (Connect, in the Document panel) or make it longer.")
    {
        return if one {
            t!("1 piece of thread between cuts with under {stitches} stitches or {length} mm of sewing (the shortest is {shortest} mm, at {at}): a trimmer can miss a piece that short. Join it to what's beside it (Connect, in the Document panel) or make it longer.", stitches = stitches, length = length, shortest = shortest, at = at)
        } else {
            t!("{n} pieces of thread between cuts with under {stitches} stitches or {length} mm of sewing (the shortest is {shortest} mm, at {at}): a trimmer can miss a piece that short. Join it to what's beside it (Connect, in the Document panel) or make it longer.", n = n, stitches = stitches, length = length, shortest = shortest, at = at)
        };
    }
    if let Some((n, one, rest)) = count_prefix(message, "spot", "spots")
        && let Some(rest) = rest.strip_prefix("where ")
        && let Some((holes, rest)) = rest.split_once(" or more needle points fall within ")
        && let Some((distance, rest)) = rest.split_once(" mm of each other (up to ")
        && let Some((most, rest)) = rest.split_once(", at ")
        && let Some((at, _tail)) = rest.split_once("): that many holes in one place can cut the cloth or break the thread. Short stitches (on a satin's tight curves) and a wider tip spread them.")
    {
        return if one {
            t!("1 spot where {holes} or more needle points fall within {distance} mm of each other (up to {most}, at {at}): that many holes in one place can cut the cloth or break the thread. Short stitches (on a satin's tight curves) and a wider tip spread them.", holes = holes, distance = distance, most = most, at = at)
        } else {
            t!("{n} spots where {holes} or more needle points fall within {distance} mm of each other (up to {most}, at {at}): that many holes in one place can cut the cloth or break the thread. Short stitches (on a satin's tight curves) and a wider tip spread them.", n = n, holes = holes, distance = distance, most = most, at = at)
        };
    }
    if let Some(rest) = message.strip_prefix("Thread piles up over ")
        && let Some((n, rest)) = number_prefix(rest)
        && let Some(rest) = rest.strip_prefix(" mm² (")
        && let Some((density, rest)) = number_prefix(rest)
        && let Some(rest) = rest.strip_prefix(" mm of it in one square millimetre at ")
        && let Some((at, _tail)) = rest.split_once("; a single layer of satin is about 5): stitching that thick is stiff and breaks needles. Open the spacing, or keep objects from lying on top of each other there.")
    {
        return t!("Thread piles up over {n} mm² ({density} mm of it in one square millimetre at {at}; a single layer of satin is about 5): stitching that thick is stiff and breaks needles. Open the spacing, or keep objects from lying on top of each other there.", n = n, density = density, at = at);
    }
    if let Some(rest) = message.strip_prefix("Part of this shape ")
        && let Some((why, _tail)) = rest.split_once("; it's filled instead.")
    {
        return t!(
            "Part of this shape {reason}; it's filled instead.",
            reason = cli_reason_text(why)
        );
    }
    if let Some(rest) = message.strip_prefix("Couldn't work out this object's stitches (")
        && let Some((why, _tail)) = rest.split_once(
            "); it's left out. Try another stitch type, Object › Path › Clean Up, or Simplify.",
        )
    {
        return t!(
            "Couldn't work out this object's stitches ({reason}); it's left out. Try another stitch type, Object › Path › Clean Up, or Simplify.",
            reason = cli_reason_text(why)
        );
    }
    message.to_string()
}

/// `--hoop`: `130x180`, or `100` for a square.
fn parse_hoop(v: &str) -> std::result::Result<(f64, f64), String> {
    let square = || v.parse::<f64>().ok().map(|s| format!("{s}x{s}"));
    zigzag::document::parse_hoop(v)
        .or_else(|| zigzag::document::parse_hoop(&square()?))
        .ok_or_else(|| {
            cli_tr("use WIDTHxHEIGHT in mm, e.g. 130x180, each side 10 to 1000").to_string()
        })
}

/// `--place`: `FILE`, or `FILE@X,Y` (mm from the hoop's center).
fn parse_place(v: &str) -> std::result::Result<(PathBuf, Option<(f64, f64)>), String> {
    if let Some((file, at)) = v.rsplit_once('@')
        && let Some((x, y)) = at.split_once(',')
        && let (Ok(x), Ok(y)) = (x.trim().parse::<f64>(), y.trim().parse::<f64>())
        && x.is_finite()
        && y.is_finite()
    {
        return Ok((PathBuf::from(file), Some((x, y))));
    }
    Ok((PathBuf::from(v), None))
}

fn write_output(doc: &Document, d: &Design, path: &Path, hoop: (f64, f64)) -> Result<()> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let bytes = match ext.as_str() {
        "html" => {
            let info = zigzag::formats::worksheet::WorksheetInfo {
                title: doc.name.clone(),
                fabric: fabric_name(doc.settings.fabric().id).to_string(),
                hoop: Some((
                    format!(
                        "{} × {} mm",
                        zigzag::params::fmt_num(hoop.0),
                        zigzag::params::fmt_num(hoop.1)
                    ),
                    hoop.0,
                    hoop.1,
                )),
                background: [255, 255, 255],
                names: doc.object_names(),
                spm: 400.0,
                ..Default::default()
            };
            zigzag::formats::worksheet::html(d, &info)?.into_bytes()
        }
        "svg" => preview::write_svg(d, &preview::PreviewOptions { hoop_mm: Some(hoop), ..Default::default() }).into_bytes(),
        "png" => preview::render_png(d, &preview::PreviewOptions { hoop_mm: Some(hoop), ..Default::default() }, 1200)?,
        other => zigzag::formats::write_format_with(d, other, &doc.settings.export_options())
            .map_err(|_| anyhow::anyhow!(
                "{}",
                t!("unknown output format '.{format}' (use .pes .dst .exp .jef .vp3 .pec .pen .svg .png, or .html for a worksheet)", format = other)
            ))?,
    };
    std::fs::write(path, bytes).with_context(|| t!("writing {file}", file = path.display()))?;
    eprintln!("{}", t!("wrote {path}", path = path.display()));
    // (And what goes beside it: BERNINA's thread colors beside an EXP.)
    let (written, kept) = zigzag::formats::write_companions(d, &ext, path)
        .with_context(|| t!("writing companion files for {file}", file = path.display()))?;
    for p in written {
        eprintln!("{}", t!("wrote {path}", path = p.display()));
    }
    for p in kept {
        eprintln!(
            "{}",
            t!("kept {path} as it was (not ZigZag's)", path = p.display())
        );
    }
    Ok(())
}

fn print_checks(doc: &Document, d: &Design, hoop: (f64, f64)) {
    let names = doc.object_names();
    for issue in checks::check(&doc.shapes, d, &doc.plan_options(), Some(hoop)) {
        let level = match issue.level {
            Level::Error => cli_tr("error"),
            Level::Warning => cli_tr("warning"),
            Level::Info => cli_tr("note"),
        };
        match issue.shape {
            Some(i) => eprintln!("{level}: {}: {}", names[i], cli_issue_text(&issue.message)),
            None => eprintln!("{level}: {}", cli_issue_text(&issue.message)),
        }
    }
}

/// `zigzag machines`'s two lines for one profile: name and hoops, then what
/// choosing it (`--machine`) changes besides the hoop (`Profile::apply`) -
/// easy to miss otherwise, since picking a machine doesn't ask for them.
fn machine_lines(p: &zigzag::machine::profile::Profile) -> String {
    let hoops: Vec<String> = p
        .hoops
        .iter()
        .map(|&h| zigzag::document::format_hoop(h))
        .collect();
    let min_stitch = p
        .min_stitch_mm
        .map(|m| t!("; min stitch {mm} mm", mm = zigzag::params::fmt_num(m)))
        .unwrap_or_default();
    let lock = p
        .lock
        .map(|l| t!("; lock {lock}", lock = l.format()))
        .unwrap_or_default();
    let link = p
        .link
        .and_then(|id| zigzag::machine::profile::LINKS.iter().find(|l| l.0 == id))
        .map(|l| t!("; sends over {link}", link = l.1))
        .unwrap_or_default();
    format!(
        "{:<15} {}\n{:<15} {}{}{}{}{}{}",
        p.id,
        p.name,
        "",
        t!("hoops {hoops} mm", hoops = hoops.join(", ")),
        p.format
            .map(|f| t!("; reads .{format}", format = f))
            .unwrap_or_default(),
        min_stitch,
        lock,
        link,
        if p.tested {
            cli_tr("; sewn from ZigZag")
        } else {
            ""
        }
    )
}

/// What `--machine`, or a saved file, set besides the fabric, cap order and
/// overlaps (already shown next to this): easy to miss otherwise, since it
/// isn't asked for on this run of `zigzag info` or `zigzag convert`.
fn settings_note(s: &zigzag::document::Settings) -> String {
    let mut note = String::new();
    if let Some(m) = s.machine.as_deref() {
        note.push_str(&t!(", machine {machine}", machine = m));
    }
    if s.min_stitch_mm != zigzag::document::DEFAULT_MIN_STITCH_MM {
        note.push_str(&t!(
            ", min stitch {mm} mm",
            mm = zigzag::params::fmt_num(s.min_stitch_mm)
        ));
    }
    if s.lock != zigzag::formats::Lock::default() {
        note.push_str(&t!(", lock {lock}", lock = s.lock.format()));
    }
    note
}

fn summary(d: &Design) {
    let b = d.bounds();
    eprintln!(
        "{}",
        t!(
            "{width} × {height} mm, {stitches} stitches, {colors} colors, {trims} trims",
            width = format!("{:.1}", b.width() / 10.0),
            height = format!("{:.1}", b.height() / 10.0),
            stitches = d.stitch_count(),
            colors = d.blocks.len(),
            trims = d.trim_count()
        )
    );
    for (i, blk) in d.blocks.iter().enumerate() {
        let n: usize = blk.runs.iter().map(|r| r.pts.len()).sum();
        let hex = format!(
            "#{:02x}{:02x}{:02x}",
            blk.color[0], blk.color[1], blk.color[2]
        );
        eprintln!(
            "{}",
            t!(
                "  color {color}: {hex}, {stitches} stitches",
                color = i + 1,
                hex = hex,
                stitches = n
            )
        );
    }
}

fn usb(cmd: UsbCmd) -> Result<()> {
    use zigzag::machine::usb::{self, Drives};
    let drives = usb::System.list();
    match cmd {
        UsbCmd::List => {
            if drives.is_empty() {
                bail!("{}", cli_tr("no USB drive plugged in"));
            }
            for d in &drives {
                let free = d
                    .free
                    .map(|f| t!(", {size} free", size = zigzag::machine::wlan::bytes(f)))
                    .unwrap_or_default();
                println!("{}  ({}{free})", d.name, d.path.display());
            }
        }
        UsbCmd::Send {
            input,
            to,
            format,
            eject,
        } => {
            let ext = input
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let stem = input
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let files: Vec<(&str, Vec<u8>)> = if ext == "svg" {
                let doc = Document::open(&input)
                    .with_context(|| t!("opening {file}", file = input.display()))?;
                let d = doc.plan();
                let fmt = format
                    .as_deref()
                    .or_else(|| {
                        doc.settings
                            .machine
                            .as_deref()
                            .and_then(zigzag::machine::profile::builtin_named)
                            .and_then(|p| p.format)
                    })
                    .unwrap_or("pes");
                let fmt = zigzag::machine::profile::machine_format(fmt)
                    .filter(|f| *f != "pen")
                    .ok_or_else(|| {
                        anyhow::anyhow!(t!(
                            "can't write .{format} (pes, dst, exp, jef, vp3, pec)",
                            format = fmt
                        ))
                    })?;
                let encoded =
                    zigzag::formats::write_format_with(&d, fmt, &doc.settings.export_options())
                        .with_context(|| {
                            t!(
                                "writing .{format} for {file}",
                                format = fmt,
                                file = input.display()
                            )
                        })?;
                let mut v = vec![(fmt, encoded)];
                v.extend(zigzag::formats::companions(&d, fmt));
                v
            } else if let Some(fmt) = zigzag::machine::profile::machine_format(&ext) {
                vec![(
                    fmt,
                    std::fs::read(&input)
                        .with_context(|| t!("reading {file}", file = input.display()))?,
                )]
            } else {
                bail!(
                    "{}",
                    cli_tr("send an .svg or a machine file (.pes .dst .exp .jef .vp3 .pec)")
                );
            };
            let drive = match &to {
                Some(t) => drives
                    .iter()
                    .find(|d| d.name == *t || d.path == std::path::Path::new(t))
                    .ok_or_else(|| {
                        anyhow::anyhow!(t!(
                            "no drive called {drive}: `zigzag usb list` lists them",
                            drive = t
                        ))
                    })?,
                None => match drives.as_slice() {
                    [one] => one,
                    [] => bail!("{}", cli_tr("no USB drive plugged in")),
                    _ => bail!(
                        "{}",
                        cli_tr("more than one drive: pick one with --to (`zigzag usb list`)")
                    ),
                },
            };
            let w = usb::send(&drive.path, &stem, &files).with_context(|| {
                t!("writing {file} to {drive}", file = stem, drive = drive.name)
            })?;
            for f in &w.files {
                println!("{}", t!("wrote {path}", path = f.display()));
            }
            if eject {
                usb::System
                    .eject(&drive.path)
                    .with_context(|| t!("ejecting {drive}", drive = drive.name))?;
                println!(
                    "{}",
                    t!("ejected {drive}: you can unplug it", drive = drive.name)
                );
            }
        }
    }
    Ok(())
}

fn wlan(cmd: WlanCmd) -> Result<()> {
    use zigzag::machine::wlan::{self, Wlan};
    let w = Wlan::real();
    let find = |w: &Wlan| {
        eprintln!("{}", cli_tr("searching this network for machines…"));
        w.find(&|_, _| {})
    };
    let describe = |host: &str, i: &wlan::Info| {
        let field = i
            .field_mm
            .map(|(a, b)| {
                t!(
                    ", sews {width} × {height} mm",
                    width = zigzag::params::fmt_num(a),
                    height = zigzag::params::fmt_num(b)
                )
            })
            .unwrap_or_default();
        format!(
            "{host:<16} {}{field}, {} {}",
            i.label(),
            cli_tr("firmware"),
            i.firmware
        )
    };
    match cmd {
        WlanCmd::Find => {
            let found = find(&w);
            if found.is_empty() {
                bail!(
                    "{}",
                    cli_tr(
                        "no machine found. Is it on and awake, with Wireless LAN Enable on and joined to the same (2.4 GHz) network? You can also give its address (Settings, Wireless LAN › Others on the machine)."
                    )
                );
            }
            for f in &found {
                println!("{}", describe(&f.host, &f.info));
            }
        }
        WlanCmd::Info { host } => {
            let i = w
                .info(&host)
                .with_context(|| t!("getting information from {host}", host = host))?;
            println!("{}", describe(&host, &i));
            if !i.takes_designs {
                println!("{}", cli_tr("takes designs: no (its transfer is off)"));
            }
            if let Some(m) = i.max_bytes {
                println!("{}", t!("largest file: {size}", size = wlan::bytes(m)));
            }
            let m = w
                .memory(&host)
                .with_context(|| t!("reading memory from {host}", host = host))?;
            println!(
                "{}",
                t!(
                    "Wi-Fi pocket: {free} free of {total}; {n} design{suffix} in it",
                    free = wlan::bytes(m.free),
                    total = wlan::bytes(m.total),
                    n = m.files.len(),
                    suffix = if m.files.len() == 1 || cli_language() == "zh_Hans" {
                        ""
                    } else {
                        "s"
                    }
                )
            );
        }
        WlanCmd::Send { input, to } => {
            let ext = input
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            // Convert first, so design errors show before the search.
            let (name, bytes, field) = if ext == "svg" {
                let doc = Document::open(&input)
                    .with_context(|| t!("opening {file}", file = input.display()))?;
                let d = doc.plan();
                let bytes =
                    zigzag::formats::write_format_with(&d, "pes", &doc.settings.export_options())
                        .with_context(|| t!("writing PES for {file}", file = input.display()))?;
                let b = d.bounds();
                let size = (b.width() / 10.0, b.height() / 10.0);
                (format!("{}.pes", doc.name), bytes, Some(size))
            } else if wlan::FORMATS.contains(&ext.as_str()) {
                let name = input
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                (
                    name,
                    std::fs::read(&input)
                        .with_context(|| t!("reading {file}", file = input.display()))?,
                    None,
                )
            } else {
                bail!(
                    "{}",
                    t!(
                        "send an .svg, or a {formats} file",
                        formats = wlan::FORMATS.map(|f| format!(".{f}")).join(", ")
                    )
                );
            };
            let host = match to {
                Some(h) => h,
                None => match find(&w).as_slice() {
                    [one] => one.host.clone(),
                    [] => bail!(
                        "{}",
                        cli_tr("no machine found on this network: give its address with --to")
                    ),
                    many => bail!(
                        "{}\n{}",
                        cli_tr("more than one machine found; pick one with --to:"),
                        many.iter()
                            .map(|f| describe(&f.host, &f.info))
                            .collect::<Vec<_>>()
                            .join("\n")
                    ),
                },
            };
            let info = w
                .info(&host)
                .with_context(|| t!("getting information from {host}", host = host))?;
            if let (Some((dw, dh)), Some((fw, fh))) = (field, info.field_mm)
                && (dw > fw + 0.05 || dh > fh + 0.05)
            {
                bail!(
                    "{}",
                    t!(
                        "the design is {width} × {height} mm and {machine} sews at most {max_width} × {max_height} mm",
                        width = zigzag::params::fmt_num(dw),
                        height = zigzag::params::fmt_num(dh),
                        machine = info.label(),
                        max_width = zigzag::params::fmt_num(fw),
                        max_height = zigzag::params::fmt_num(fh)
                    )
                );
            }
            eprintln!(
                "{}",
                t!(
                    "sending {name} ({size}) to {machine}…",
                    name = name,
                    size = wlan::bytes(bytes.len() as u64),
                    machine = info.label()
                )
            );
            let r = w
                .send(&host, &name, &bytes)
                .with_context(|| t!("sending {name} to {host}", name = name, host = host))?;
            match r.stored_as {
                Some(n) => println!(
                    "{}",
                    t!(
                        "sent: it's in the machine's Wi-Fi pocket as {name}",
                        name = n
                    )
                ),
                None => println!("{}", cli_tr("sent: it's in the machine's Wi-Fi pocket")),
            }
        }
    }
    Ok(())
}

#[cfg(not(feature = "ble"))]
fn skitch(_cmd: SkitchCmd, _name: Option<String>, _scan: u64) -> Result<()> {
    bail!(
        "{}",
        cli_tr(
            "this build has no Bluetooth support; rebuild with `cargo build --release --features ble`"
        )
    )
}

#[cfg(feature = "ble")]
fn skitch(cmd: SkitchCmd, name: Option<String>, scan: u64) -> Result<()> {
    use zigzag::machine::skitch::Skitch;
    let rt =
        tokio::runtime::Runtime::new().with_context(|| cli_tr("starting the Bluetooth runtime"))?;
    rt.block_on(async move {
        // Convert before connecting so design errors show up immediately.
        let design = match &cmd {
            SkitchCmd::Send { input, .. } => Some(
                zigzag::design_from_svg(input)
                    .with_context(|| t!("converting {file}", file = input.display()))?,
            ),
            _ => None,
        };
        eprintln!("{}", cli_tr("scanning for Skitch…"));
        let m = Skitch::connect(std::time::Duration::from_secs(scan), name.as_deref())
            .await
            .with_context(|| cli_tr("connecting to Brother Skitch"))?;
        let result = async {
            match cmd {
                SkitchCmd::Info => {
                    let i = m.info().await.with_context(|| cli_tr("reading machine information"))?;
                    let (status, err) = m.state().await.with_context(|| cli_tr("reading machine status"))?;
                    println!("{}", t!("model:    {model}", model = i.model));
                    println!("{}", t!("serial:   {serial}", serial = i.serial));
                    println!("{}", t!("firmware: {version}", version = i.software_version));
                    println!(
                        "{}",
                        t!(
                            "area:     {width} × {height} mm",
                            width = format!("{:.1}", i.max_width as f64 / 10.0),
                            height = format!("{:.1}", i.max_height as f64 / 10.0)
                        )
                    );
                    println!(
                        "{}",
                        t!(
                            "status:   {status} (error {error})",
                            status = format!("{status:?}"),
                            error = format!("0x{err:02x}")
                        )
                    );
                }
                SkitchCmd::Settings { label, log } => {
                    use zigzag::machine::capture;
                    let now = m
                        .settings()
                        .await
                        .with_context(|| cli_tr("reading machine settings"))?;
                    let last = log
                        .as_ref()
                        .and_then(|f| std::fs::read_to_string(f).ok())
                        .and_then(|t| t.lines().last().map(str::to_string))
                        .and_then(|l| l.rsplit('\t').next().map(str::to_string))
                        .map(|h| {
                            h.split_whitespace()
                                .filter_map(|b| {
                                    u8::from_str_radix(b.trim_matches(['[', ']']), 16).ok()
                                })
                                .collect::<Vec<u8>>()
                        });
                    let marks = last
                        .as_ref()
                        .map(|l| capture::changed(l, &now))
                        .unwrap_or_default();
                    println!("{}", capture::hex(&now, &marks));
                    if !marks.is_empty() {
                        println!("{}", t!("changed: bytes {bytes}", bytes = format!("{marks:?}")));
                    }
                    if let Some(f) = log {
                        use std::io::Write;
                        let mut file = std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(&f)
                            .with_context(|| t!("opening settings log {file}", file = f.display()))?;
                        writeln!(file, "{label}\t{}", capture::hex(&now, &[]))
                            .with_context(|| t!("writing settings log {file}", file = f.display()))?;
                    }
                }
                SkitchCmd::Status => {
                    let (status, err) = m.state().await.with_context(|| cli_tr("reading machine status"))?;
                    let p = m.progress().await.with_context(|| cli_tr("reading sewing progress"))?;
                    println!(
                        "{}",
                        t!(
                            "status: {status} (error {error}), stitch {stitch}, {time}s",
                            status = format!("{status:?}"),
                            error = format!("0x{err:02x}"),
                            stitch = p.current_stitch,
                            time = p.current_time_s
                        )
                    );
                }
                SkitchCmd::Send { trace, sew, .. } => {
                    let d = design.unwrap();
                    summary(&d);
                    let info = m.info().await.with_context(|| cli_tr("reading machine information"))?;
                    let b = d.bounds();
                    if b.width() > info.max_width as f64 || b.height() > info.max_height as f64 {
                        bail!(
                            "{}",
                            t!(
                                "design is {width} × {height} mm but the machine's area is {max_width} × {max_height} mm",
                                width = format!("{:.1}", b.width() / 10.0),
                                height = format!("{:.1}", b.height() / 10.0),
                                max_width = format!("{:.1}", info.max_width as f64 / 10.0),
                                max_height = format!("{:.1}", info.max_height as f64 / 10.0)
                            )
                        );
                    }
                    let pen = zigzag::formats::pen::encode(&d);
                    eprintln!("{}", t!("uploading {n} bytes…", n = pen.bytes.len()));
                    m.upload(&pen, |f| eprint!("\r  {:3.0}%", f * 100.0))
                        .await
                        .with_context(|| cli_tr("uploading the design"))?;
                    eprintln!("{}", cli_tr("\nuploaded"));
                    if trace {
                        m.mask_trace()
                            .await
                            .with_context(|| cli_tr("tracing the design outline"))?;
                        eprintln!("{}", cli_tr("tracing outline"));
                    }
                    if sew {
                        m.start_sewing()
                            .await
                            .with_context(|| cli_tr("starting sewing"))?;
                        eprintln!("{}", cli_tr("sewing started"));
                    }
                }
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        let _ = m.disconnect().await;
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command_at<'a>(mut command: Command, path: &[&'a str]) -> Command {
        for name in path {
            command = command
                .find_subcommand_mut(name)
                .unwrap_or_else(|| panic!("missing subcommand {name}"))
                .clone();
        }
        command
    }

    fn help_at(language: &'static str, path: &[&str], long: bool) -> String {
        cli_set(language);
        let mut command = command_at(command_for(language), path);
        if long {
            command.render_long_help().to_string()
        } else {
            command.render_help().to_string()
        }
    }

    #[test]
    fn requested_language_accepts_both_spellings_and_rejects_other_codes() {
        let args = |values: &[&str]| {
            std::iter::once("zigzag")
                .chain(values.iter().copied())
                .map(OsString::from)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            requested_language(&args(&["--lang", "zh_Hans"])).unwrap(),
            "zh_Hans"
        );
        assert_eq!(
            requested_language(&args(&["usb", "--lang=en", "list"])).unwrap(),
            "en"
        );
        assert_eq!(
            requested_language(&args(&["usb", "send", "--lang=zh_Hans"])).unwrap(),
            "zh_Hans"
        );
        assert!(requested_language(&args(&["--lang", "zh_CN"])).is_err());
        assert!(requested_language(&args(&["--lang=de"])).is_err());
        assert!(requested_language(&args(&["--lang="])).is_err());
        let error = requested_language(&args(&["--lang=zh_Hans", "--lang=de"]))
            .unwrap_err()
            .to_string();
        assert!(error.contains("无效"), "{error}");
        assert_eq!(cli_language(), "zh_Hans");
        cli_set("en");
        assert_eq!(
            requested_language(&args(&["--", "--lang=zh_Hans"])).unwrap(),
            "en"
        );
    }

    #[test]
    fn language_is_global_and_does_not_change_command_semantics() {
        cli_set("zh_Hans");
        let matches = command_for("zh_Hans")
            .try_get_matches_from([
                "zigzag",
                "usb",
                "send",
                "in.svg",
                "--to",
                "drive",
                "--format",
                "pes",
                "--lang=zh_Hans",
            ])
            .unwrap();
        let cli = Cli::from_arg_matches(&matches).unwrap();
        assert_eq!(cli.lang, "zh_Hans");
        let Cmd::Usb {
            cmd: UsbCmd::Send { to, format, .. },
        } = cli.cmd
        else {
            panic!("wrong command");
        };
        assert_eq!(to.as_deref(), Some("drive"));
        assert_eq!(format.as_deref(), Some("pes"));
        cli_set("en");
    }

    #[test]
    fn requested_help_paths_work_in_english_and_chinese() {
        for path in [
            vec![],
            vec!["convert"],
            vec!["usb", "send"],
            vec!["wlan"],
            vec!["skitch"],
        ] {
            let english = help_at("en", &path, false);
            assert!(english.contains("Usage:"), "{path:?}: {english}");
            assert!(english.contains("--help"), "{path:?}: {english}");
            assert!(english.contains("--lang <LANG>"), "{path:?}: {english}");
            let chinese = help_at("zh_Hans", &path, false);
            assert!(chinese.contains("用法:"), "{path:?}: {chinese}");
            assert!(chinese.contains("选项:"), "{path:?}: {chinese}");
            assert!(!chinese.contains("Usage:"), "{path:?}: {chinese}");
            assert!(!chinese.contains("Options:"), "{path:?}: {chinese}");
            assert!(!chinese.contains("Arguments:"), "{path:?}: {chinese}");
            assert!(!chinese.contains("[OPTIONS]"), "{path:?}: {chinese}");
            assert!(!chinese.contains("<COMMAND>"), "{path:?}: {chinese}");
            assert!(!chinese.contains("Print help"), "{path:?}: {chinese}");
            assert!(!chinese.contains("[default:"), "{path:?}: {chinese}");
            assert!(
                !chinese.contains("[possible values:"),
                "{path:?}: {chinese}"
            );
            assert!(chinese.contains("--lang <LANG>"), "{path:?}: {chinese}");
            let long = help_at("zh_Hans", &path, true);
            assert!(long.contains("用法:"), "{path:?}: {long}");
            assert!(!long.contains("Usage:"), "{path:?}: {long}");
        }
        let root = help_at("zh_Hans", &[], false);
        assert!(root.contains("命令:"));
        assert!(root.contains("界面语言"));
        assert!(!root.contains("Interface language"));
        let send = help_at("zh_Hans", &["usb", "send"], false);
        assert!(send.contains("参数:"));
        assert!(send.contains("设计"));
        cli_set("en");
    }

    #[test]
    fn english_machine_and_settings_output_is_unchanged() {
        cli_set("en");
        let p = zigzag::machine::profile::builtin_named("melco-summit").unwrap();
        assert!(machine_lines(p).contains("; min stitch 0.4 mm"));
        let mut s = zigzag::document::Settings::default();
        s.min_stitch_mm = 0.4;
        assert_eq!(settings_note(&s), ", min stitch 0.4 mm");
    }

    #[test]
    fn chinese_checks_keep_values_but_translate_the_sentence() {
        cli_set("zh_Hans");
        let text = cli_issue_text("Design is 120.0 × 90.0 mm; the hoop sews 100 × 100 mm.");
        assert_eq!(
            text,
            "设计尺寸为 120.0 × 90.0 mm；绣框可绣范围为 100 × 100 mm。"
        );
        let text = cli_issue_text(
            "Satin only 0.8 mm wide on average: too narrow to look smooth. Use Run.",
        );
        assert!(text.contains("0.8 mm") && text.contains("缎面针"), "{text}");
        cli_set("en");
    }

    #[test]
    fn machine_lines_says_nothing_extra_for_a_plain_profile() {
        let p = zigzag::machine::profile::builtin_named("janome-550e").unwrap();
        let s = machine_lines(p);
        assert!(s.contains("janome-550e"));
        assert!(s.contains("hoops 200x360"));
        assert!(s.contains("; reads .jef"));
        assert!(!s.contains("min stitch"));
        assert!(!s.contains("lock"));
        assert!(!s.contains("sends over"));
        assert!(!s.contains("sewn from ZigZag"));
    }

    #[test]
    fn machine_lines_says_what_the_machine_changes() {
        // Drops stitches under 0.4 mm (see profiles.json): worth knowing
        // before `--machine melco-summit` quietly merges short stitches.
        let p = zigzag::machine::profile::builtin_named("melco-summit").unwrap();
        let s = machine_lines(p);
        assert!(s.contains("; min stitch 0.4 mm"), "{s}");
        assert!(!s.contains("; lock"), "{s}");
        assert!(!s.contains("sends over"), "{s}");
    }

    #[test]
    fn machine_lines_says_how_a_linked_machine_is_reached() {
        let p = zigzag::machine::profile::builtin_named("brother-skitch").unwrap();
        let s = machine_lines(p);
        assert!(s.contains("; sends over Bluetooth (Brother Skitch)"), "{s}");
        assert!(s.contains("; sewn from ZigZag"), "{s}");
    }

    #[test]
    fn settings_note_is_empty_for_the_usual_settings() {
        assert_eq!(settings_note(&zigzag::document::Settings::default()), "");
    }

    #[test]
    fn settings_note_names_a_non_default_min_stitch() {
        let mut s = zigzag::document::Settings::default();
        s.min_stitch_mm = 0.4;
        assert_eq!(settings_note(&s), ", min stitch 0.4 mm");
    }

    #[test]
    fn settings_note_names_the_machine_and_a_custom_lock() {
        let mut s = zigzag::document::Settings::default();
        s.machine = Some("melco-summit".into());
        s.lock = zigzag::formats::Lock::new(zigzag::formats::LockStyle::Triangle, 0.5, 6);
        let note = settings_note(&s);
        assert!(note.contains(", machine melco-summit"), "{note}");
        assert!(note.contains(", lock triangle:0.5:6"), "{note}");
    }
}

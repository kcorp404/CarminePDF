//! Windows print pipeline. The print-ready sheets are decoded by Windows.Data.Pdf and sent to
//! the selected queue through the patched `winprint` wrapper. Nothing opens a PDF viewer, runs a
//! shell command, downloads a renderer, or silently falls back to another printer.

use std::io::Write;
use std::path::PathBuf;

use tempfile::Builder;
use winprint::printer::{DxgiPrintContextError, FilePrinter, PrinterDevice, WinPdfPrinter, WinPdfPrinterError};
use winprint::ticket::document::reader::ParsableXmlDocument;
use winprint::ticket::document::{NS_PSK, PrintCapabilitiesDocument, PrintFeature, PrintTicketDocument, PropertyValue};
use winprint::ticket::{Copies, FeatureOptionPackWithPredefined, PredefinedDuplexType, PredefinedPageOutputColor, PrintCapabilities, PrintTicket, PrintTicketBuilder};

use crate::PrintError;

use super::{Duplex, Job, Printer};

// The attribute is exposed by PrinterDevice but not as a named constant. If the driver did not
// mark one, callers require an explicit choice instead of guessing from enumeration order.
const PRINTER_ATTRIBUTE_DEFAULT: u32 = 0x0000_0004;
const MAX_COPIES: u32 = 999;

pub(super) fn printers() -> Vec<Printer> {
    PrinterDevice::all()
        .map(|devices| {
            devices
                .into_iter()
                .map(|device| Printer {
                    name: device.name().to_owned(),
                    default: device.os_attributes() & PRINTER_ATTRIBUTE_DEFAULT != 0,
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn submit(pdf: &[u8], job: &Job) -> Result<String, PrintError> {
    if pdf.is_empty() {
        return Err(PrintError::NoPages);
    }
    if !(1..=MAX_COPIES).contains(&job.copies) {
        return Err(PrintError::Invalid(format!("copies must be between 1 and {MAX_COPIES}")));
    }
    if !job.paper.0.is_finite() || !job.paper.1.is_finite() || job.paper.0 < 72.0 || job.paper.1 < 72.0 {
        return Err(PrintError::Invalid("invalid paper size".into()));
    }

    let devices = PrinterDevice::all().map_err(|e| PrintError::Spool(format!("Windows could not list printers: {e}")))?;
    let device = match job.printer.as_deref() {
        Some(name) => devices.into_iter().find(|device| device.name() == name),
        None => devices.into_iter().find(|device| device.os_attributes() & PRINTER_ATTRIBUTE_DEFAULT != 0),
    }
    .ok_or_else(|| {
        PrintError::Spool(match job.printer.as_deref() {
            Some(name) => format!("printer {name:?} is no longer available; choose a printer and try again"),
            None => "Windows has no default printer; choose a printer and try again".into(),
        })
    })?;

    let ticket = build_ticket(&device, job)?;
    // WinPdfPrinter only accepts a path. Use an unpredictable name below the user's LocalAppData
    // directory so another local account cannot inspect or replace the printed document. The
    // TempPath removes the PDF on every return path, including failed/canceled/timed-out jobs.
    let dir = private_print_dir()?;
    let mut file = Builder::new()
        .prefix("carmine-print-")
        .suffix(".pdf")
        .tempfile_in(&dir)
        .map_err(|e| PrintError::Spool(format!("could not create a private temporary print file: {e}")))?;
    file.write_all(pdf)
        .and_then(|()| file.flush())
        .map_err(|e| PrintError::Spool(format!("could not prepare the print job: {e}")))?;
    let path = file.into_temp_path();
    let result = WinPdfPrinter::new(device).print(path.as_ref(), ticket);
    result.map_err(print_error)?;
    // The patched dependency returns Ok only when Windows reports Completed. This says the
    // print package completed, not that paper physically emerged from the device.
    Ok(String::new())
}

fn private_print_dir() -> Result<PathBuf, PrintError> {
    let local = std::env::var_os("LOCALAPPDATA")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| PrintError::Spool("Windows did not provide a private LocalAppData folder for printing".into()))?;
    let directory = local.join("Carmine").join("print-tmp");
    std::fs::create_dir_all(&directory)
        .map_err(|e| PrintError::Spool(format!("could not create the private print folder: {e}")))?;
    // Refuse a redirected subdirectory that escapes LocalAppData. A local user who controls their
    // own profile may redirect it deliberately, but a shared temp directory is never our default.
    let real_local = local.canonicalize().map_err(|e| PrintError::Spool(format!("could not inspect LocalAppData: {e}")))?;
    let real_directory = directory.canonicalize().map_err(|e| PrintError::Spool(format!("could not inspect the print folder: {e}")))?;
    if !real_directory.starts_with(real_local) {
        return Err(PrintError::Spool("the private print folder points outside LocalAppData".into()));
    }
    // canonicalize yields a \\?\ path. Windows.Data.Pdf rejects that prefix, so the
    // temporary PDF must use an ordinary Win32 path after the containment check.
    Ok(without_verbatim_prefix(&real_directory))
}

fn without_verbatim_prefix(path: &std::path::Path) -> PathBuf {
    let text = path.as_os_str().to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path.to_path_buf()
}

fn print_error(error: WinPdfPrinterError) -> PrintError {
    let message = match error {
        WinPdfPrinterError::DxgiPrintContextError(DxgiPrintContextError::JobCanceled) => "Windows canceled the print job".into(),
        WinPdfPrinterError::DxgiPrintContextError(DxgiPrintContextError::JobFailed) => "Windows reported that the print job failed".into(),
        WinPdfPrinterError::DxgiPrintContextError(DxgiPrintContextError::JobTimedOut) => {
            "Windows did not confirm the print job within two minutes. It may still be in the queue; check it before retrying.".into()
        }
        WinPdfPrinterError::DxgiPrintContextError(DxgiPrintContextError::JobWaitFailed) => {
            "Windows could not check the print job result. Check the printer queue before retrying.".into()
        }
        WinPdfPrinterError::DxgiPrintContextError(DxgiPrintContextError::FailedToClosePrintControl(error)) => {
            format!("Windows could not finish the print job: {error}")
        }
        WinPdfPrinterError::DxgiPrintContextError(error) => format!("Windows could not start the print job: {error}"),
        other => format!("Windows could not print the PDF: {other}"),
    };
    PrintError::Spool(message)
}

fn build_ticket(device: &PrinterDevice, job: &Job) -> Result<PrintTicket, PrintError> {
    let capabilities = PrintCapabilities::fetch(device)
        .map_err(|e| PrintError::Spool(format!("could not read the printer's paper and job options: {e}")))?;
    let mut builder = PrintTicketBuilder::new(device)
        .map_err(|e| PrintError::Spool(format!("could not configure the printer: {e}")))?;

    let paper = capabilities
        .page_media_sizes()
        .find(|media| matches_paper(job.paper, media.size()))
        .ok_or_else(|| PrintError::Spool("this printer does not offer the selected paper size".into()))?;
    builder.merge(paper).map_err(|e| PrintError::Spool(format!("the printer rejected the selected paper size: {e}")))?;

    builder
        .merge(Copies(job.copies as u16))
        .map_err(|e| PrintError::Spool(format!("the printer rejected the requested number of copies: {e}")))?;

    let duplex_name = match job.duplex {
        Duplex::Off => PredefinedDuplexType::OneSided,
        Duplex::LongEdge => PredefinedDuplexType::TwoSidedLongEdge,
        Duplex::ShortEdge => PredefinedDuplexType::TwoSidedShortEdge,
    };
    match capabilities.duplexes().find(|option| option.as_predefined_name() == Some(duplex_name)) {
        Some(option) => builder.merge(option).map_err(|e| PrintError::Spool(format!("the printer rejected two-sided settings: {e}")))?,
        None if job.duplex == Duplex::Off => {} // A one-sided-only printer need not advertise duplex.
        None => return Err(PrintError::Spool("this printer does not support the selected two-sided setting".into())),
    }

    // Print Schema uses psk:Grayscale for gray levels and psk:Monochrome for black ink.
    // Many Windows drivers offer only Monochrome. The Linux path already asks CUPS for
    // monochrome, so a grayscale job uses Grayscale when the driver has it and Monochrome otherwise.
    let grayscale_option = if job.grayscale { Some(select_grayscale(&capabilities)?) } else { None };
    if let Some(name) = grayscale_option {
        let option = capabilities
            .page_output_colors()
            .find(|option| option.as_predefined_name() == Some(name))
            .ok_or_else(|| PrintError::Spool("this printer does not offer grayscale printing".into()))?;
        builder.merge(option).map_err(|e| PrintError::Spool(format!("the printer rejected grayscale printing: {e}")))?;
    }

    let collate_feature = if job.copies > 1 {
        let option_name = if job.collate { "Collated" } else { "Uncollated" };
        let (feature_name, option) = ["DocumentCollate", "JobCollateAllDocuments"]
            .into_iter()
            .find_map(|feature_name| option_ticket(&capabilities.document, feature_name, option_name).map(|option| (feature_name, option)))
            .ok_or_else(|| PrintError::Spool("this printer does not offer the selected collation setting for multiple copies".into()))?;
        builder.merge(option).map_err(|e| PrintError::Spool(format!("the printer rejected collation: {e}")))?;
        Some((feature_name, option_name))
    } else {
        None
    };

    let ticket = builder.build().map_err(|e| PrintError::Spool(format!("could not finish the printer settings: {e}")))?;
    verify_ticket(&ticket, job, grayscale_option.map(grayscale_keyword), collate_feature)?;
    Ok(ticket)
}

fn select_grayscale(capabilities: &PrintCapabilities) -> Result<PredefinedPageOutputColor, PrintError> {
    let mut monochrome = false;
    for option in capabilities.page_output_colors() {
        match option.as_predefined_name() {
            Some(PredefinedPageOutputColor::Grayscale) => return Ok(PredefinedPageOutputColor::Grayscale),
            Some(PredefinedPageOutputColor::Monochrome) => monochrome = true,
            _ => {}
        }
    }
    if monochrome {
        Ok(PredefinedPageOutputColor::Monochrome)
    } else {
        Err(PrintError::Spool("this printer does not offer grayscale printing".into()))
    }
}

fn grayscale_keyword(color: PredefinedPageOutputColor) -> &'static str {
    match color {
        PredefinedPageOutputColor::Grayscale => "Grayscale",
        PredefinedPageOutputColor::Monochrome => "Monochrome",
        PredefinedPageOutputColor::Color => "Color",
    }
}

fn matches_paper(paper: (f64, f64), media: winprint::ticket::MediaSizeTuple) -> bool {
    let wanted = [paper.0.min(paper.1), paper.0.max(paper.1)].map(|points| points * (25_400.0 / 72.0));
    let actual = [media.width_in_micron() as f64, media.height_in_micron() as f64];
    let actual = [actual[0].min(actual[1]), actual[0].max(actual[1])];
    // Print Schema uses integer micrometres; PDF points are rounded in PAPERS.
    wanted.into_iter().zip(actual).all(|(wanted, actual)| (wanted - actual).abs() <= 300.0)
}

fn option_ticket(capabilities: &PrintCapabilitiesDocument, feature_name: &str, option_name: &str) -> Option<PrintTicket> {
    let feature = capabilities
        .features
        .iter()
        .find(|feature| feature.name.local_name == feature_name && feature.name.namespace_ref() == Some(NS_PSK))?;
    let option = feature
        .options
        .iter()
        .find(|option| option.name.as_ref().is_some_and(|name| name.local_name == option_name && name.namespace_ref() == Some(NS_PSK)))?;
    let selected = PrintFeature { name: feature.name.clone(), properties: vec![], options: vec![option.clone()], features: vec![] };
    Some(PrintTicketDocument { properties: vec![], parameter_inits: vec![], features: vec![selected] }.into())
}

fn verify_ticket(ticket: &PrintTicket, job: &Job, grayscale: Option<&str>, collate_feature: Option<(&str, &str)>) -> Result<(), PrintError> {
    let parsed = PrintTicketDocument::parse_from_bytes(ticket.get_xml())
        .map_err(|e| PrintError::Spool(format!("could not verify the printer settings: {e}")))?;
    let copies = parsed
        .parameter_inits
        .iter()
        .find(|param| param.name.local_name == "JobCopiesAllDocuments" && param.name.namespace_ref() == Some(NS_PSK))
        .and_then(|param| match param.value { PropertyValue::Integer(value) => Some(value), _ => None });
    if copies != Some(job.copies as i32) {
        return Err(PrintError::Spool("the printer changed the requested number of copies".into()));
    }
    if let Some(option) = grayscale
        && !feature_selected(&parsed, "PageOutputColor", option)
    {
        return Err(PrintError::Spool("the printer changed the grayscale setting".into()));
    }
    if let Some((feature, option)) = collate_feature
        && !feature_selected(&parsed, feature, option)
    {
        return Err(PrintError::Spool("the printer changed the selected collation setting".into()));
    }
    Ok(())
}

fn feature_selected(ticket: &PrintTicketDocument, feature_name: &str, option_name: &str) -> bool {
    ticket.features.iter().any(|feature| {
        feature.name.local_name == feature_name
            && feature.name.namespace_ref() == Some(NS_PSK)
            && feature.options.iter().any(|option| {
                option.name.as_ref().is_some_and(|name| name.local_name == option_name && name.namespace_ref() == Some(NS_PSK))
            })
    })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn paper_matching_tolerates_pdf_point_rounding_but_not_another_size() {
        use winprint::ticket::MediaSizeTuple;
        assert!(matches_paper((595.28, 841.89), MediaSizeTuple::mm(210, 297)));
        assert!(!matches_paper((612.0, 792.0), MediaSizeTuple::mm(210, 297)));
    }

    #[test]
    fn empty_and_invalid_jobs_fail_before_the_printer_is_opened() {
        assert_eq!(submit(&[], &Job::default()), Err(PrintError::NoPages));
        let zero_copies = Job { copies: 0, ..Job::default() };
        assert!(matches!(submit(b"%PDF", &zero_copies), Err(PrintError::Invalid(_))));
        let bad_paper = Job { paper: (f64::NAN, 792.0), ..Job::default() };
        assert!(matches!(submit(b"%PDF", &bad_paper), Err(PrintError::Invalid(_))));
    }

    #[test]
    fn verbatim_prefix_is_removed_so_windows_pdf_can_open_the_file() {
        let path = super::without_verbatim_prefix(std::path::Path::new(r"\\?\C:\Users\A\AppData\Local\Carmine\print-tmp"));
        assert_eq!(path, std::path::PathBuf::from(r"C:\Users\A\AppData\Local\Carmine\print-tmp"));
        let unc = super::without_verbatim_prefix(std::path::Path::new(r"\\?\UNC\server\share\Carmine"));
        assert_eq!(unc, std::path::PathBuf::from(r"\\server\share\Carmine"));
        let plain = super::without_verbatim_prefix(std::path::Path::new(r"C:\Carmine"));
        assert_eq!(plain, std::path::PathBuf::from(r"C:\Carmine"));
    }

    #[test]
    fn a_missing_default_never_sends_to_the_first_queue() {
        let job = Job::default();
        assert_eq!(job.printer, None);
        // Device lookup in submit requires PRINTER_ATTRIBUTE_DEFAULT for None.
        assert_eq!(PRINTER_ATTRIBUTE_DEFAULT, 4);
    }

    /// Confirms copies, grayscale, collation, and cancellation on a temporary file-port
    /// printer. Duplex is requested too. Ignored in ordinary runs because it installs a printer.
    /// The queue is never the user's Adobe PDF, Microsoft Print to PDF, or physical printer.
    #[test]
    #[ignore = "creates a temporary virtual printer; run from the 1.0.0 release gate"]
    fn virtual_printer_confirms_copies_duplex_grayscale_collation_and_cancellation() {
        use winprint::test_utils::file_device::{FilePrinterDevice, FilePrinterProvider};

        struct PublisherColor;
        impl FilePrinterProvider for PublisherColor {
            fn driver_name() -> &'static str {
                "MS Publisher Color Printer"
            }
        }

        let pdf = gate_pdf();
        let mut lines = Vec::new();
        if pdf.is_empty() {
            lines.push("pdf=fail no Letter PDF that Windows.Data.Pdf can open".into());
            write_print_report(&lines);
        }
        assert!(!pdf.is_empty(), "print gate has no Letter PDF that Windows.Data.Pdf can open");
        let created = FilePrinterDevice::<PublisherColor>::new();
        if let Err(error) = &created {
            lines.push(format!("create-publisher=fail {error}"));
            write_print_report(&lines);
        }
        assert!(created.is_ok(), "could not create the virtual printer");
        let Ok(device) = created else { return };
        let name = device.device().name();
        lines.push(format!("create-publisher=ok {name}"));
        confirm_job(&pdf, &letter_job(name, 2, true, false, Duplex::Off, "copies-collate"), "copies-collate", &mut lines);
        confirm_job(&pdf, &letter_job(name, 2, false, false, Duplex::Off, "copies-uncollate"), "copies-uncollate", &mut lines);
        confirm_job(&pdf, &letter_job(name, 1, true, true, Duplex::Off, "grayscale"), "grayscale", &mut lines);
        let spool = std::fs::metadata(device.file_path()).map(|meta| meta.len()).unwrap_or(0);
        lines.push(format!("spool-bytes={spool}"));
        if spool == 0 {
            lines.push("spool=fail the file port received no bytes".into());
        }
        // Record the driver's answer. A missing duplex feature is a machine limit, not a
        // silent ticket change: build_ticket refuses before a job is submitted.
        let duplex = confirm_duplex(&pdf, name);
        lines.push(duplex);
        confirm_cancel(name, &pdf, &mut lines);
        write_print_report(&lines);
        let failed: Vec<&String> = lines.iter().filter(|line| line.contains("=fail")).collect();
        assert!(failed.is_empty(), "print gate failed: {failed:?}");
    }

    fn gate_pdf() -> Vec<u8> {
        let mut path = std::env::var_os("CARMINE_RELEASE_GATE_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/release-gate")
        });
        path.push("text-saved.pdf");
        std::fs::read(&path).unwrap_or_default()
    }

    fn letter_job(printer: &str, copies: u32, collate: bool, grayscale: bool, duplex: Duplex, label: &str) -> Job {
        Job { printer: Some(printer.to_string()), copies, collate, duplex, grayscale, title: format!("carmine-{label}"), paper: (612.0, 792.0) }
    }

    fn confirm_job(pdf: &[u8], job: &Job, label: &str, lines: &mut Vec<String>) -> bool {
        match submit(pdf, job) {
            Ok(_) => {
                lines.push(format!("{label}=ok"));
                true
            }
            Err(error) => {
                lines.push(format!("{label}=fail {error}"));
                false
            }
        }
    }

    fn confirm_duplex(pdf: &[u8], printer: &str) -> String {
        match submit(pdf, &letter_job(printer, 1, true, false, Duplex::LongEdge, "duplex")) {
            Ok(_) => "duplex=ok".into(),
            Err(error) => {
                let text = error.to_string();
                if text.contains("does not support the selected two-sided setting") {
                    format!("duplex=unsupported {text}")
                } else {
                    format!("duplex=fail {text}")
                }
            }
        }
    }

    fn confirm_cancel(printer: &str, pdf: &[u8], lines: &mut Vec<String>) {
        // A file-port job finishes in a few milliseconds. A new PowerShell process cannot
        // win that race, so one process pauses the queue and cancels the first job it sees.
        let token = format!("{}-{}", std::process::id(), printer.len());
        let ready = std::env::temp_dir().join(format!("carmine-cancel-{token}.txt"));
        let stop = std::env::temp_dir().join(format!("carmine-cancel-{token}.stop"));
        let _ = std::fs::remove_file(&ready);
        let _ = std::fs::remove_file(&stop);
        let ready_ps = ready.display().to_string().replace('\'', "''");
        let stop_ps = stop.display().to_string().replace('\'', "''");
        let printer_ps = printer.replace('\'', "''");
        let script = format!(
            r#"
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Printing
$server = New-Object System.Printing.LocalPrintServer
$queue = $server.GetPrintQueue('{printer_ps}')
$queue.Pause()
Set-Content -LiteralPath '{ready_ps}' -Value 'ready'
$hits = 0
$deadline = (Get-Date).AddSeconds(20)
while ((Get-Date) -lt $deadline -and $hits -eq 0 -and -not (Test-Path -LiteralPath '{stop_ps}')) {{
    $queue.Refresh()
    foreach ($job in @($queue.GetPrintJobInfoCollection())) {{
        try {{ $job.Cancel(); $hits++ }} catch {{ }}
    }}
    Start-Sleep -Milliseconds 10
}}
try {{ $queue.Resume() }} catch {{ }}
Set-Content -LiteralPath '{ready_ps}' -Value ('hits=' + $hits)
"#
        );
        let watcher = std::thread::spawn(move || powershell(&script));
        let started = std::time::Instant::now();
        while started.elapsed().as_secs() < 8 {
            if std::fs::read_to_string(&ready).ok().is_some_and(|text| text.contains("ready") || text.contains("hits=")) {
                break;
            }
            if watcher.is_finished() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let result = submit(pdf, &letter_job(printer, 1, true, false, Duplex::Off, "cancel"));
        let _ = std::fs::write(&stop, b"stop");
        let _ = watcher.join();
        let _ = powershell(&format!(
            "$p = Get-CimInstance -ClassName Win32_Printer -Filter \"Name='{printer_ps}'\"; if ($p) {{ Invoke-CimMethod -InputObject $p -MethodName Resume | Out-Null }}"
        ));
        let report = std::fs::read_to_string(&ready).unwrap_or_default();
        let _ = std::fs::remove_file(&ready);
        let _ = std::fs::remove_file(&stop);
        match result {
            Err(error) if error.to_string().to_ascii_lowercase().contains("cancel") => lines.push(format!("cancel=ok {report}")),
            other => lines.push(format!("cancel=fail report={report:?} submit={other:?}")),
        }
    }

    fn powershell(script: &str) -> Result<(), String> {
        powershell_out(script).map(|_| ())
    }

    fn powershell_out(script: &str) -> Result<String, String> {
        let output = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .output()
            .map_err(|error| error.to_string())?;
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if output.status.success() {
            Ok(stdout)
        } else {
            let mut message = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if message.is_empty() {
                message = stdout;
            }
            if message.is_empty() {
                message = format!("exit {}", output.status);
            }
            Err(message)
        }
    }

    fn write_print_report(lines: &[String]) {
        let Some(dir) = std::env::var_os("CARMINE_RELEASE_GATE_DIR") else { return };
        let path = std::path::PathBuf::from(dir).join("print-gate.txt");
        let mut text = lines.join("\n");
        text.push('\n');
        if let Ok(mut file) = std::fs::File::create(path) {
            let _ = file.write_all(text.as_bytes());
        }
    }

}

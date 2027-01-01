//! Convert one PDF to every target and report size and time: `convbench IN.pdf OUT_DIR`.
//! `convbench --to-pdf IN.docx OUT.pdf` converts the other way.

use pdfcraft_convert::{Target, from_pdf, to_pdf};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, input, out] = args.as_slice() {
        if flag == "--to-pdf" {
            let extension = input.rsplit_once('.').map_or("", |(_, e)| e);
            let result = std::fs::read(input).map_err(|e| e.to_string()).and_then(|b| to_pdf(extension, b).map_err(|e| e.to_string()));
            match result.and_then(|pdf| std::fs::write(out, pdf).map_err(|e| e.to_string())) {
                Ok(()) => return,
                Err(e) => {
                    println!("FAILED\t{e}");
                    std::process::exit(1);
                }
            }
        }
    }
    let [_, input, out] = args.as_slice() else {
        eprintln!("usage: convbench IN.pdf OUT_DIR | convbench --to-pdf IN OUT.pdf");
        std::process::exit(2);
    };
    let bytes = match std::fs::read(input) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("{input}: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = std::fs::create_dir_all(out) {
        eprintln!("{out}: {e}");
        std::process::exit(1);
    }
    let targets = [
        (Target::Docx, "layout.docx"),
        (Target::Pptx, "oxide.pptx"),
        (Target::Xlsx, "oxide.xlsx"),
        (Target::Html, "oxide.html"),
        (Target::Markdown, "oxide.md"),
        (Target::Text, "oxide.txt"),
    ];
    for (target, name) in targets {
        let start = Instant::now();
        let result = from_pdf(bytes.clone(), target, "Benchmark");
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        match result {
            Ok(data) => {
                let path = std::path::Path::new(out).join(name);
                let written = std::fs::write(&path, &data).is_ok();
                println!("{name}\tok={written}\t{} bytes\t{ms:.1} ms", data.len());
            }
            Err(e) => println!("{name}\tFAILED\t{e}\t{ms:.1} ms"),
        }
    }
}

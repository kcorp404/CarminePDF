# Carmine PDF

Open a PDF, fill it in, save a copy. You can do the whole thing with the Wi-Fi off.

Carmine is a native desktop PDF reader and editor by K-CORP. It runs locally without an account. Read and annotate documents, fill forms and organize pages. For important documents, keep the original and check the saved copy in a second viewer.

[Downloads and checksums](https://github.com/kcorp404/CarminePDF/releases/latest) · [Report an issue](https://github.com/kcorp404/CarminePDF/issues) · [Build status](https://github.com/kcorp404/CarminePDF/actions/workflows/packages.yml)

[Website](https://kcorp404.github.io/CarminePDF/) · [Fill a PDF offline](https://kcorp404.github.io/CarminePDF/fill-pdf-offline.html) · [Rearrange pages](https://kcorp404.github.io/CarminePDF/organize-pdf-pages.html)

[![Carmine PDF with the Field Journal open on Windows](docs/hero.webp)](https://kcorp404.github.io/CarminePDF/)

## Try it on these two documents

| Fill a form | Organize a document |
| --- | --- |
| [![Editable workshop form](docs/fields.webp)](docs/fields.webp) | [![Page thumbnails](docs/organize.webp)](docs/organize.webp) |
| [Workshop form](https://kcorp404.github.io/CarminePDF/workshop.pdf) · Change the name and tick a box. | [Field journal](https://kcorp404.github.io/CarminePDF/field-notes.pdf) · Move the last page to the front. |

Save a copy and reopen it in another viewer. Both files use fictional examples.

## Install

Windows 10 and 11 x64 are the main targets. Use the unsigned per-user installer or extract the portable ZIP to a writable folder. Keep the DLLs, fonts, models and icons beside the executable.

macOS and Linux are experimental. Download only packages attached to the release. The macOS DMG targets Apple Silicon and uses an ad hoc signature without notarization. Linux builds target x86-64 systems with glibc 2.39 or later. Use the DEB on Ubuntu 24.04+ or Debian 13+, RPM on recent Fedora, or the pacman package on Arch. The tar archive includes a portable folder.

## Build

Install stable Rust 1.95 or newer, a native compiler toolchain and Git. The Rust UI uses egui, eframe and wgpu. Source package names retain the upstream pdfcraft identifier. Build the desktop app from the repository root.

    cargo build --locked --release -p pdfcraft --bin carmine

For Windows use the x64 MSVC toolchain, Windows SDK, PowerShell 7 and Inno Setup 6. Run the following to create the installer and portable ZIP. Packaging downloads a checksum-verified Microsoft DirectX Shader Compiler archive if absent.

    pwsh -File packaging/carmine/windows/package.ps1

For macOS or Linux, see the [build workflow](.github/workflows/packages.yml) for OS dependencies and the optional pinned font checkout. Run the corresponding script on the target OS.

    bash packaging/carmine/macos/package.sh
    bash packaging/carmine/linux/package.sh

## Contributing

Include the OS, version, steps and expected result in bug reports. Recreate problems using a fictional document. Keep personal PDFs, real signatures and private account data out of public issues. For patches include a focused regression test or a short manual check. The parser and tools live in crates, and the desktop entry point is in apps/pdfcraft.

## Credits

Carmine is an independent fork of [PdfCraft v0.11.0](https://github.com/storytold/pdfcraft/tree/3e30645). Thank you to the ArtCraft team and PdfCraft contributors. Carmine is unaffiliated with ArtCraft. The application code is available under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). See [NOTICE](NOTICE), [asset credits](ATTRIBUTION.md), [K-CORP mark terms](assets/brand/LICENSE-K-CORP.txt) and individual third-party licenses.

## Support Carmine

If you use Carmine and want to support my work on it, you can [buy me a coffee ☕](https://buymeacoffee.com/KPMUSIC).

[More from K-CORP](https://kcorp404.github.io/) · [KLC](https://github.com/kcorp404/KLC) · [TeleSimple](https://github.com/kcorp404/TeleSimple)

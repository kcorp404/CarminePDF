# Contributing to Carmine

The quickest way to help is to reproduce a problem with a fictional document. A blank page with two lines of text can be more useful than a full report or contract.

## File a useful issue

1. Open a copy, repeat the steps, then close and reopen the saved copy.
2. Note the version, OS and package type. For display issues include the GPU and scaling.
3. If another viewer shows something different, say which viewer you used.
4. Share instructions for creating the example. Never upload a customer's PDF, a real signature, a private key or a screen capture that shows personal details. Covering text with a rectangle can leave the underlying data intact.

## First patch

Use stable Rust and Git. See the [build steps](README.md#build) for the full app. For a small first test, run the geometry library in isolation.

    cargo test --locked -p pdfcraft-geom --lib

| If you are working on | Start here |
| --- | --- |
| Page rotation and layout | [Geometry](crates/geom/src/lib.rs) |
| Reordering or deleting pages | [Page editing tests](crates/organize/src/tests.rs) |
| Form data and comments | [XML and XFDF tests](crates/xfdf/src/tests.rs) |
| Keyboard shortcuts and dialogs | [Desktop UI](crates/ui-egui/src) |
| Installers | [Native package scripts](packaging/carmine) |

Keep a change focused. Include a failing example, fix the behavior, then run the same checks as the pull request workflow.

    cargo test --locked --lib -p pdfcraft-geom -p pdfcraft-organize -p pdfcraft-xfdf

For UI work, include a manual check on a named OS and use only fictional content in screenshots. Explain any limitations. If you used a coding agent, review the diff yourself and tell us what you tested.

Please keep upstream credits and licenses in place. New code should be compatible with the project's dual MIT and Apache-2.0 licenses. Document the source and redistribution terms for any new asset.

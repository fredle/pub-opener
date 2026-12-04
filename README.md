# PUB Opener - Open .pub Files & Convert to PDF

Open Publisher (.pub) files without Publisher and save them as PDF or
pictures.

Publisher has been retired, and Word and PowerPoint cannot open .pub files.
Years of newsletters, church bulletins, flyers and family documents are
stuck in them. PUB Opener reads the file itself, shows every page, and
saves it as a PDF, as PNG or JPG pictures, or as plain text. Nothing is
uploaded: files never leave the PC.

## What it does

- Opens .pub files from Publisher 98 to 2021: by drag and drop, with
  **Open**, or from Explorer's **Open with** (registered for the current
  user; it never takes over the default app).
- Shows the pages with thumbnails down the side, **Whole page** or **Page
  width**, zoom in steps, and next and previous page with the arrow keys or
  Page Up/Down (Home and End go to the first and last page).
- **Save as PDF** (Ctrl+S): all pages in one PDF. Shapes and text stay
  vector and the text stays selectable; pictures are embedded. Windows
  metafile pictures (WMF/EMF, common in Publisher clip art) are drawn at
  300 dpi.
- **Pictures**: every page or just the current one as PNG or JPG, at a
  resolution you choose (36 to 600 dpi; the dialog shows the pixel size).
- **Text**: copy all the text to the clipboard or save it as a .txt file
  (UTF-8), page by page.
- **Folders**: drop a folder (or several .pub files) to convert every .pub
  in it and its subfolders to PDF, beside each original or into one folder
  (keeping the subfolders). Each file shows Done with its page count, or
  why it failed. A batch never overwrites a file: a taken name becomes
  `name (2).pdf`.
- Honest about fidelity: the window says pages are redrawn from the file,
  a page with a picture it cannot draw gets a warning pill, and fonts that
  are not installed (and the similar ones used instead) are listed.

## How the pages are drawn

The file is parsed by **libmspub** and **librevenge** from the Document
Liberation Project (the code LibreOffice uses), compiled from source into
the exe; see `THIRD_PARTY.md`. libmspub describes each page as shapes,
pictures and text boxes. The app lays the text out itself, with the real
widths of the installed fonts:

- text wraps inside its box, in columns, with the paragraph's alignment,
  indents, spacing and line spacing;
- linked text boxes continue the story where the previous box stopped;
- text keeps clear of pictures and text boxes placed over it;
- a box whose text is cut off mid-paragraph (usually because a font is
  missing and the stand-in is wider) is shrunk to fit rather than cut;
- missing fonts are replaced by similar installed ones (Franklin Gothic,
  Gill Sans, Garamond, condensed faces narrowed to their width).

Pages are then drawn with resvg (screen and pictures) and svg2pdf (PDF).
What differs from Publisher: WordArt and effects such as shadows on text,
3-D and some gradients are simplified, custom tab stops are not known
(tabs go to every half inch), and text wrap is approximated (libmspub does
not say which objects text wraps around, so text avoids every picture and
text box drawn above it).

## Free and unlocked

Everything is free in 1.0: open, view and convert any number of files and
folders. `src/license.rs` holds a one-off unlock (an Ed25519-signed key,
`PUB1.<email>.<signature>`, checked offline) that would remove a 5-file
batch limit, but `BUY_URL` is empty, so there is no limit and no buy or
licence screen. The embedded public key is a placeholder and must be
replaced before `BUY_URL` is set.

## Install

- Microsoft Store: search for "PUB Opener".
- Or download the installer from
  [GitHub Releases](https://github.com/fredle/pub-opener/releases).

It installs per user, needs no admin rights and updates itself.

## Data and privacy

- Settings (recent files, picture format and resolution, where batch PDFs
  go, page fit, auto-update) are in `%LOCALAPPDATA%\PubOpener\settings.json`.
- Files are read and converted on the PC. Nothing is uploaded.
- No telemetry, no accounts, no ads. The network is used only for the
  update check against GitHub Releases (about once a day, can be turned
  off) and, if you choose to send it, the "What would make this better?"
  feedback note.

## Development

```text
cargo build --release
cargo test --release              # the app
cargo test --release --workspace  # also mspub-sys
```

The C and C++ sources in `vendor/` are compiled by `mspub-sys/build.rs`
with the `cc` crate (MSVC); nothing needs installing. `PUB_DEBUG=1` builds
libmspub with its debug messages on.
`cargo run --release -p mspub-sys --example dump -- file.pub out.json`
writes libmspub's drawing calls as JSON.

`cargo test --release -- --ignored render_samples` writes every page of
the files in `tests/samples/` (from Apache POI's test data) to
`target/render` as PNG, SVG, PDF and TXT for checking by eye.

Store screenshots: `cargo run --release -- --shots target/shots` (add
`--theme dark`) draws four made-up scenes: a garden club newsletter in the
viewer, the pictures dialog, and a parish folder being converted and done.

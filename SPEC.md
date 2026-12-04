# PUB Opener - Open .pub Files & Convert to PDF

Open Publisher (.pub) files without Publisher and save them as PDF or pictures.

## Problem

Microsoft retired Publisher in October 2026 and Microsoft 365 subscribers can no longer open their .pub files: newsletters, church bulletins, flyers, family documents. Word and PowerPoint cannot open them. The Store leader (PUB Expert) is the #24 best-selling app on the whole Store with a 2.3-star rating; reviewers say they paid $40-49 and pages came out scrambled or the app crashed.

## Features (1.0)

- Open .pub files (Publisher 98 to 2021) by drag and drop, file picker, or as the registered Open-with handler; parse them with the open-source libmspub library (Document Liberation Project, MPL-2.0) through librevenge, rendering each page to SVG
- Vendor the C++ sources (librevenge, libmspub and what they need: boost headers, ICU or a small stand-in for the little of it libmspub uses, zlib) inside the repo and compile them from build.rs with the cc crate on the MSVC toolchain, statically linked, so cargo build works on a clean GitHub windows-latest runner with no system installs. Keep their licence files and add THIRD_PARTY.md. Do not install MSYS2, vcpkg or anything system-wide; if vendoring proves impossible, stop and say exactly why
- Page viewer: rendered page (SVG rasterised with resvg), page thumbnails down the side, zoom, fit width or page, next and previous with the keyboard
- Save as PDF (all pages, vector where possible via svg2pdf or similar, embedded images kept), save pages as PNG or JPG at a chosen DPI, and copy or save all text as TXT
- Batch: drop a folder, convert every .pub in it (and subfolders) to PDF beside the original or into a chosen folder, with a per-file result list (done, or failed with the reason)
- Honest fidelity note in the window: complex WordArt and some effects may differ from Publisher; show a warning pill on pages where unsupported content was met, if that can be detected
- Free: open, view and convert unlimited single files, and batches of up to 5 files. A one-off unlock removes the batch limit
- Licence module modelled on C:/devel/code/mp3-converter/src/license.rs (read that file): an Ed25519-signed key checked offline, with its own key prefix PUB1. Leave BUY_URL empty in 1.0, so the limits are off and no Buy or licence UI shows until a licence server exists; embed a well-formed placeholder public key marked to be replaced
- No ads, no account, nothing uploaded; no network use beyond the update check and the feedback box

## Non-goals

- No editing of .pub files and no saving back to .pub
- No DOCX export in 1.0 (layout would not survive)
- No cloud conversion
- No claim to be made by or affiliated with Microsoft; never use the word Microsoft in the product name

## Evidence of demand

- https://apps.microsoft.com/detail/9mzm6tf48d41
- https://support.microsoft.com/en-us/publisher
